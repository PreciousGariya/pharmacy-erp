use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::{crypt, db, str};
use serde::Serialize;
use serde_json::{Value, json};

use super::{EncounterKind, EncounterStatus, IntegrationStatus};
use crate::modules::customers::{CustomerKind, CustomerStatus};
use crate::modules::prescriptions::PrescriptionStatus;
use crate::modules::rbac::Permission;
use crate::modules::saas::{self, Feature};
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, medicines};
use crate::shared::{contains, money};

const READERS: &[Permission] = &[Permission::IntegrationManage, Permission::PrescriptionsVerify];

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    name: String,
    key_id: String,
    status: IntegrationStatus,
    customer_id: i64,
    /// When the hospital last sent a message that was taken.
    heard_at: Option<Timestamp>,
    created_at: Timestamp,
}

pub async fn index(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(READERS)?);
    let rows = db::query!(
        "SELECT i.id, i.name, i.key_id, i.status, i.customer_id,
             (SELECT MAX(e.created_at) FROM integration_events e WHERE e.integration_id = i.id) AS heard_at, i.created_at
         FROM integrations i WHERE i.tenant_id = {tenant_id} AND i.branch_id = {branch_id} ORDER BY i.id"
    )
    .select_as::<Row>()
    .await?;

    Ok(Json(json!({ "data": rows })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewIntegration {
    #[validate(required, max_length(255))]
    name: String,
}

/// Connects a hospital to the selected branch. Its account starts without credit, so an approver of
/// payments decides when it may take goods. The secret is in this answer only.
pub async fn store(
    tenancy: Tenancy,
    Valid(input): Valid<NewIntegration>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::IntegrationManage)?);
    saas::require(tenant_id, Feature::Hospital).await?;
    let (key_id, secret) = (str::random(20), str::random(48));
    let sealed = crypt::encrypt_string(&secret)?;

    let id = db::transaction(async |_| {
        let (now, zero) = (laravel::now(), money::zero());
        let (kind, active, status) = (CustomerKind::Retail, CustomerStatus::Active, IntegrationStatus::Active);
        let customer_id = db::query!(
            "INSERT INTO customers (tenant_id, name, credit_limit, kind, status, created_at, updated_at)
             VALUES ({tenant_id}, {input.name}, {zero}, {kind}, {active}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        let id = db::query!(
            "INSERT INTO integrations (tenant_id, branch_id, name, key_id, secret, customer_id, status, created_by,
                 created_at, updated_at)
             VALUES ({tenant_id}, {branch_id}, {input.name}, {key_id}, {sealed}, {customer_id}, {status},
                 {tenancy.user_id}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        record(
            &tenancy,
            "integration.created",
            branch_id,
            id,
            json!({ "name": input.name }),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({ "data": { "id": id, "key_id": key_id, "secret": secret } })),
    ))
}

async fn record(
    tenancy: &Tenancy,
    action: &'static str,
    branch_id: i64,
    id: i64,
    details: Value,
) -> laravel::Result<()> {
    audit::record(
        tenancy
            .event(action)
            .branch(branch_id)
            .target("integration", id)
            .details(details),
    )
    .await
}

async fn lock_active(tenant_id: i64, branch_id: i64, id: i64) -> laravel::Result<()> {
    let status = db::query!(
        "SELECT status FROM integrations
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
    )
    .scalar::<IntegrationStatus>()
    .await?
    .or_abort(404)?;
    if status == IntegrationStatus::Revoked {
        laravel::abort!(409, "This connection was revoked.");
    }

    Ok(())
}

/// Replaces the secret. The old one stops working at once.
pub async fn renew_secret(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::IntegrationManage)?);
    let secret = str::random(48);
    let sealed = crypt::encrypt_string(&secret)?;

    db::transaction(async |_| {
        lock_active(tenant_id, branch_id, id).await?;
        let now = laravel::now();
        db::query!("UPDATE integrations SET secret = {sealed}, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
        record(&tenancy, "integration.secret_renewed", branch_id, id, json!({})).await
    })
    .await?;

    Ok(Json(json!({ "data": { "secret": secret } })))
}

pub async fn revoke(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::IntegrationManage)?);

    db::transaction(async |_| {
        lock_active(tenant_id, branch_id, id).await?;
        let (now, revoked) = (laravel::now(), IntegrationStatus::Revoked);
        db::query!("UPDATE integrations SET status = {revoked}, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
        record(&tenancy, "integration.revoked", branch_id, id, json!({})).await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, db::FromRow)]
struct MappingRow {
    code: String,
    medicine_id: i64,
    medicine: String,
    mapped_by: String,
}

pub async fn mappings(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(READERS)?);
    let rows = db::query!(
        "SELECT c.code, c.medicine_id, m.name AS medicine, u.name AS mapped_by
         FROM integration_medicines c
         JOIN integrations i ON i.id = c.integration_id
         JOIN medicines m ON m.id = c.medicine_id
         JOIN users u ON u.id = c.mapped_by
         WHERE c.tenant_id = {tenant_id} AND i.branch_id = {branch_id} AND i.id = {id} ORDER BY c.code"
    )
    .select_as::<MappingRow>()
    .await?;

    Ok(Json(json!({ "data": rows })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Mapping {
    #[validate(required, max_length(100))]
    code: String,
    /// Forgets the code without one.
    medicine_id: Option<i64>,
}

/// Says which medicine a hospital's code means. A wrong one would dispense a wrong medicine, so only
/// a pharmacist may.
pub async fn map(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Mapping>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsVerify)?);

    db::transaction(async |_| {
        lock_active(tenant_id, branch_id, id).await?;
        db::query!("DELETE FROM integration_medicines WHERE integration_id = {id} AND code = {input.code}")
            .delete()
            .await?;
        if let Some(medicine_id) = input.medicine_id {
            laravel::abort_unless(!medicines::find(tenant_id, &[medicine_id]).await?.is_empty(), 404)?;
            let now = laravel::now();
            db::query!(
                "INSERT INTO integration_medicines (tenant_id, integration_id, code, medicine_id, mapped_by, created_at)
                 VALUES ({tenant_id}, {id}, {input.code}, {medicine_id}, {tenancy.user_id}, {now})"
            )
            .insert()
            .await?;
        }
        record(&tenancy, "integration.code_mapped", branch_id, id, json!(input)).await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::query]
pub struct Filter {
    /// Part of the patient's name, or the hospital's number of the visit.
    search: Option<String>,
    status: Option<EncounterStatus>,
    before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct EncounterRow {
    id: i64,
    external_id: String,
    kind: EncounterKind,
    patient_external_id: String,
    patient_name: String,
    ward: Option<String>,
    status: EncounterStatus,
    hospital: String,
    opened_at: Timestamp,
    discharged_at: Option<Timestamp>,
}

#[derive(Serialize, db::FromRow)]
struct OrderRow {
    #[serde(skip)]
    encounter_id: i64,
    id: i64,
    number: String,
    status: PrescriptionStatus,
    /// Base units still to dispense.
    left: i64,
}

#[derive(Serialize, db::FromRow)]
struct SaleRow {
    #[serde(skip)]
    encounter_id: i64,
    id: i64,
    number: String,
    total: laravel::numeric::Decimal,
}

/// The hospital's patients of this branch, with their orders and charges.
pub async fn encounters(tenancy: Tenancy, Query(filter): Query<Filter>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsView)?);
    let term = filter.search.as_deref().unwrap_or("").trim();
    let (like, before) = (contains(term), filter.before.unwrap_or(i64::MAX));
    let mut rows = db::query!(
        "SELECT e.id, e.external_id, e.kind, e.patient_external_id, e.patient_name, e.ward, e.status,
             i.name AS hospital, e.opened_at, e.discharged_at
         FROM encounters e JOIN integrations i ON i.id = e.integration_id
         WHERE e.tenant_id = {tenant_id} AND e.branch_id = {branch_id} AND e.id < {before}
           AND ({filter.status} IS NULL OR e.status = {filter.status})
           AND (e.patient_name LIKE {like} OR e.external_id = {term})
         ORDER BY e.id DESC LIMIT 26"
    )
    .select_as::<EncounterRow>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);
    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    if ids.is_empty() {
        return Ok(Json(json!({ "data": [], "next_before": null })));
    }
    let orders = db::query!(
        "SELECT p.encounter_id, p.id, p.number, p.status,
             CAST((SELECT SUM(i.quantity - i.dispensed) FROM prescription_items i WHERE i.prescription_id = p.id) AS SIGNED)
                 AS `left`
         FROM prescriptions p WHERE p.tenant_id = {tenant_id} AND p.encounter_id IN ({...ids}) ORDER BY p.id"
    )
    .select_as::<OrderRow>()
    .await?;
    let sales = db::query!(
        "SELECT encounter_id, id, number, total FROM sales
         WHERE tenant_id = {tenant_id} AND encounter_id IN ({...ids}) ORDER BY id"
    )
    .select_as::<SaleRow>()
    .await?;
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["orders"] = json!(
                orders
                    .iter()
                    .filter(|order| order.encounter_id == row.id)
                    .collect::<Vec<_>>()
            );
            value["sales"] = json!(
                sales
                    .iter()
                    .filter(|sale| sale.encounter_id == row.id)
                    .collect::<Vec<_>>()
            );
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}
