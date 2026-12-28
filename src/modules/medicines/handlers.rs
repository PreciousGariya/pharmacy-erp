use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Classification, Medicine, MedicineStatus, find, units};
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::contains;

const PER_PAGE: i64 = 50;

#[laravel::query]
pub struct Search {
    /// Part of a name, generic name, salt or SKU, or a whole barcode.
    search: Option<String>,
    status: Option<MedicineStatus>,
    /// Show medicines after this offset.
    offset: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(query): Query<Search>) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::MedicinesView)?;

    let tenant_id = tenancy.tenant_id;
    let term = query.search.as_deref().unwrap_or("").trim();
    // shortcut: scans the tenant's medicines, add a full-text index when a search takes over 300 ms...
    let like = contains(term);
    let (status, offset, limit) = (query.status, query.offset.unwrap_or(0).max(0), PER_PAGE + 1);
    let mut ids = db::query!(
        "SELECT m.id FROM medicines m
         WHERE m.tenant_id = {tenant_id} AND ({status} IS NULL OR m.status = {status}) AND (
             m.name LIKE {like} OR m.generic_name LIKE {like} OR m.sku LIKE {like}
             OR EXISTS (SELECT 1 FROM medicine_units u WHERE u.medicine_id = m.id AND u.barcode = {term})
             OR EXISTS (SELECT 1 FROM medicine_compositions c JOIN salts s ON s.id = c.salt_id
                        WHERE c.medicine_id = m.id AND s.name LIKE {like})
         )
         ORDER BY m.name, m.id LIMIT {limit} OFFSET {offset}"
    )
    .select_as::<i64>()
    .await?;
    let next = (ids.len() as i64 == limit).then_some(offset + PER_PAGE);
    ids.truncate(PER_PAGE as usize);

    let mut medicines = details(tenant_id, &ids).await?;
    medicines.sort_by_key(|item| ids.iter().position(|id| *id == item.medicine.id));

    Ok(Json(json!({ "data": medicines, "next_offset": next })))
}

#[derive(Serialize)]
pub struct Detail {
    #[serde(flatten)]
    medicine: Medicine,
    units: Vec<super::Unit>,
    composition: Vec<Value>,
}

pub async fn details(tenant_id: i64, ids: &[i64]) -> laravel::Result<Vec<Detail>> {
    let medicines = find(tenant_id, ids).await?;
    let units = units(tenant_id, ids).await?;
    let salts = if ids.is_empty() {
        Vec::new()
    } else {
        db::query!(
            "SELECT c.medicine_id, s.name, c.strength FROM medicine_compositions c JOIN salts s ON s.id = c.salt_id
             WHERE c.tenant_id = {tenant_id} AND c.medicine_id IN ({...ids}) ORDER BY c.id"
        )
        .select_as::<(i64, String, String)>()
        .await?
    };

    Ok(medicines
        .into_iter()
        .map(|medicine| Detail {
            units: units
                .iter()
                .filter(|unit| unit.medicine_id == medicine.id)
                .cloned()
                .collect(),
            composition: salts
                .iter()
                .filter(|(id, ..)| *id == medicine.id)
                .map(|(_, salt, strength)| json!({ "salt": salt, "strength": strength }))
                .collect(),
            medicine,
        })
        .collect())
}

pub async fn show(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::MedicinesView)?;
    let medicine = details(tenancy.tenant_id, &[id]).await?.pop().or_abort(404)?;

    Ok(Json(json!({ "data": medicine })))
}

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
pub struct UnitInput {
    #[validate(required, max_length(50))]
    pub name: String,
    #[validate(min_value(1), max_value(1_000_000))]
    pub quantity: i64,
    #[validate(max_length(64))]
    pub barcode: Option<String>,
    pub saleable: bool,
}

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
pub struct SaltInput {
    #[validate(required, max_length(255))]
    pub salt: String,
    #[validate(required, max_length(50))]
    pub strength: String,
}

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
#[validate(authenticated)]
pub struct MedicineInput {
    #[validate(required, max_length(50))]
    pub sku: String,
    #[validate(required, max_length(255))]
    pub name: String,
    #[validate(max_length(255))]
    pub generic_name: Option<String>,
    #[validate(required, max_length(50))]
    pub form: String,
    #[validate(max_length(255))]
    pub manufacturer: Option<String>,
    pub classification: Classification,
    pub prescription_required: bool,
    #[validate(regex(r"^\d{4,8}$"))]
    pub hsn_code: Option<String>,
    pub gst_rate: Option<Decimal>,
    pub cold_chain: bool,
    #[validate(min_value(0))]
    pub reorder_level: Option<i64>,
    pub status: MedicineStatus,
    /// The unit with quantity 1 is the base unit.
    #[validate(max_items(20))]
    pub units: Vec<UnitInput>,
    #[validate(max_items(50))]
    pub composition: Vec<SaltInput>,
}

impl MedicineInput {
    /// The rules that span fields. Returns the base unit's name.
    pub fn check(&self) -> laravel::Result<&str> {
        if self
            .gst_rate
            .as_ref()
            .is_some_and(|rate| *rate < Decimal::from(0) || *rate > Decimal::from(100) || *rate != rate.round(2))
        {
            invalid!(gst_rate => "Enter a percentage from 0 to 100 with at most 2 decimals.");
        }
        if self.classification.is_scheduled() && !self.prescription_required {
            invalid!(prescription_required => "A scheduled medicine needs a prescription.");
        }

        let mut base = self.units.iter().filter(|unit| unit.quantity == 1);
        match (base.next(), base.next()) {
            (Some(unit), None) => Ok(&unit.name),
            _ => invalid!(units => "Exactly one unit must hold a quantity of 1: the unit you count stock in."),
        }
    }
}

pub async fn store(tenancy: Tenancy, Valid(input): Valid<MedicineInput>) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.here(Permission::MedicinesCreate)?;
    input.check()?;

    let id = db::transaction(async |_| create(&tenancy, &input).await).await?;
    let medicine = details(tenancy.tenant_id, &[id]).await?.pop();

    Ok((StatusCode::CREATED, Json(json!({ "data": medicine }))))
}

/// Adds a checked medicine. Call it in a transaction.
pub async fn create(tenancy: &Tenancy, input: &MedicineInput) -> laravel::Result<i64> {
    let tenant_id = tenancy.tenant_id;
    let manufacturer_id = manufacturer(tenant_id, input.manufacturer.as_deref()).await?;
    let now = laravel::now();
    let inserted = db::query!(
        "INSERT INTO medicines (tenant_id, sku, name, generic_name, form, manufacturer_id, classification,
             prescription_required, hsn_code, gst_rate, cold_chain, reorder_level, status, created_at, updated_at)
         VALUES ({tenant_id}, {input.sku}, {input.name}, {input.generic_name}, {input.form}, {manufacturer_id},
             {input.classification}, {input.prescription_required}, {input.hsn_code}, {input.gst_rate},
             {input.cold_chain}, {input.reorder_level}, {input.status}, {now}, {now})"
    )
    .insert_returning_id()
    .await;
    let id: i64 = duplicate_sku(inserted)?.or_abort(500)?;
    write_parts(tenant_id, id, input).await?;
    audit::record(
        tenancy
            .event("medicine.created")
            .target("medicine", id)
            .details(json!(input)),
    )
    .await?;

    Ok(id)
}

/// Replaces the medicine. Posted documents keep the names, units and rates they were posted with.
pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<MedicineInput>,
) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::MedicinesUpdate)?;
    let base_unit = input.check()?;
    let tenant_id = tenancy.tenant_id;

    db::transaction(async |_| {
        db::query!("SELECT id FROM medicines WHERE tenant_id = {tenant_id} AND id = {id} FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        let before = details(tenant_id, &[id]).await?.pop().or_abort(404)?;
        if before.medicine.base_unit != base_unit {
            let batches = db::query!("SELECT COUNT(*) FROM medicine_batches WHERE medicine_id = {id}")
                .scalar::<i64>()
                .await?;
            if batches != Some(0) {
                invalid!(units => "The base unit can't change once the medicine has batches: it would change the stock.");
            }
        }

        let manufacturer_id = manufacturer(tenant_id, input.manufacturer.as_deref()).await?;
        let now = laravel::now();
        let updated = db::query!(
            "UPDATE medicines SET sku = {input.sku}, name = {input.name}, generic_name = {input.generic_name},
                 form = {input.form}, manufacturer_id = {manufacturer_id}, classification = {input.classification},
                 prescription_required = {input.prescription_required}, hsn_code = {input.hsn_code},
                 gst_rate = {input.gst_rate}, cold_chain = {input.cold_chain}, reorder_level = {input.reorder_level},
                 status = {input.status}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await;
        duplicate_sku(updated)?;
        for table in ["medicine_compositions", "medicine_units"] {
            db::table(table).filter(db::col("medicine_id").eq(id)).delete().await?;
        }
        write_parts(tenant_id, id, &input).await?;

        audit::record(
            tenancy
                .event("medicine.updated")
                .target("medicine", id)
                .details(json!({ "before": before, "after": input })),
        )
        .await
    })
    .await?;
    let medicine = details(tenant_id, &[id]).await?.pop();

    Ok(Json(json!({ "data": medicine })))
}

async fn write_parts(tenant_id: i64, medicine_id: i64, input: &MedicineInput) -> laravel::Result<()> {
    for unit in &input.units {
        let barcode = unit
            .barcode
            .as_deref()
            .map(str::trim)
            .filter(|barcode| !barcode.is_empty());
        let inserted = db::query!(
            "INSERT INTO medicine_units (tenant_id, medicine_id, name, quantity, barcode, saleable)
             VALUES ({tenant_id}, {medicine_id}, {unit.name}, {unit.quantity}, {barcode}, {unit.saleable})"
        )
        .insert()
        .await;
        match inserted {
            Err(error) if db::is_unique_violation(&error) => {
                invalid!(units => "Each unit needs its own name, and a barcode no other medicine has.")
            }
            other => other?,
        };
    }

    for part in &input.composition {
        let salt_id = salt(tenant_id, &part.salt).await?;
        let inserted = db::query!(
            "INSERT INTO medicine_compositions (tenant_id, medicine_id, salt_id, strength)
             VALUES ({tenant_id}, {medicine_id}, {salt_id}, {part.strength})"
        )
        .insert()
        .await;
        match inserted {
            Err(error) if db::is_unique_violation(&error) => invalid!(composition => "List each salt once."),
            other => other?,
        };
    }

    Ok(())
}

async fn manufacturer(tenant_id: i64, name: Option<&str>) -> laravel::Result<Option<i64>> {
    let Some(name) = name else { return Ok(None) };

    // LAST_INSERT_ID returns the row's ID also when the name already exists...
    db::query!(
        "INSERT INTO manufacturers (tenant_id, name) VALUES ({tenant_id}, {name})
         ON DUPLICATE KEY UPDATE id = LAST_INSERT_ID(id)"
    )
    .insert_returning_id()
    .await
}

async fn salt(tenant_id: i64, name: &str) -> laravel::Result<i64> {
    db::query!(
        "INSERT INTO salts (tenant_id, name) VALUES ({tenant_id}, {name})
         ON DUPLICATE KEY UPDATE id = LAST_INSERT_ID(id)"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)
}

fn duplicate_sku<T>(result: laravel::Result<T>) -> laravel::Result<T> {
    match result {
        Err(error) if db::is_unique_violation(&error) => invalid!(sku => "A medicine with this SKU already exists."),
        other => other,
    }
}
