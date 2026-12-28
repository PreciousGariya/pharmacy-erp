use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{PrescriptionStatus, items, scans};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, medicines};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::{contains, sequences};

#[laravel::query]
pub struct Filter {
    status: Option<PrescriptionStatus>,
    /// Part of the number or the patient's name.
    search: Option<String>,
    /// Show prescriptions before this ID.
    before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    number: String,
    status: PrescriptionStatus,
    patient_name: String,
    patient_address: Option<String>,
    prescriber_name: String,
    prescriber_registration: Option<String>,
    issued_on: Date,
    notes: Option<String>,
    decided_by: Option<String>,
    decided_at: Option<Timestamp>,
    created_at: Timestamp,
}

pub async fn index(tenancy: Tenancy, Query(filter): Query<Filter>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsView)?);
    let like = contains(filter.search.as_deref().unwrap_or(""));
    let before = filter.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT p.id, p.number, p.status, p.patient_name, p.patient_address, p.prescriber_name,
             p.prescriber_registration, p.issued_on, p.notes, u.name AS decided_by, p.decided_at, p.created_at
         FROM prescriptions p
         LEFT JOIN users u ON u.id = p.decided_by
         WHERE p.tenant_id = {tenant_id} AND p.branch_id = {branch_id} AND p.id < {before}
           AND ({filter.status} IS NULL OR p.status = {filter.status})
           AND (p.number LIKE {like} OR p.patient_name LIKE {like})
         ORDER BY p.id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let items = items(tenant_id, &ids).await?;
    let scans = scans::of(tenant_id, &ids).await?;
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["items"] = json!(
                items
                    .iter()
                    .filter(|item| item.prescription_id == row.id)
                    .collect::<Vec<_>>()
            );
            value["scans"] = json!(
                scans
                    .iter()
                    .filter(|scan| scan.prescription_id == row.id)
                    .collect::<Vec<_>>()
            );
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}

#[laravel::input]
#[derive(Serialize)]
pub struct ItemInput {
    medicine_id: i64,
    /// Base units.
    #[validate(min_value(1), max_value(1_000_000))]
    quantity: i64,
    #[validate(max_length(255))]
    dosage: Option<String>,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewPrescription {
    #[validate(required, max_length(255))]
    patient_name: String,
    #[validate(max_length(500))]
    patient_address: Option<String>,
    #[validate(required, max_length(255))]
    prescriber_name: String,
    #[validate(max_length(100))]
    prescriber_registration: Option<String>,
    issued_on: Date,
    #[validate(max_length(500))]
    notes: Option<String>,
    #[validate(min_items(1), max_items(50))]
    items: Vec<ItemInput>,
}

pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewPrescription>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsDispense)?);
    let today = tenancy.today()?;
    if input.issued_on > today {
        invalid!(issued_on => "The prescription is dated in the future.");
    }

    let id = once(&tenancy, "prescription", &key, &input, async {
        let mut ids: Vec<_> = input.items.iter().map(|item| item.medicine_id).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != input.items.len() || medicines::find(tenant_id, &ids).await?.len() != ids.len() {
            invalid!(items => "Enter each medicine once.");
        }

        let number = sequences::next(tenant_id, branch_id, "RX", today).await?;
        let (status, now) = (PrescriptionStatus::Recorded, laravel::now());
        let id = db::query!(
            "INSERT INTO prescriptions (tenant_id, branch_id, number, status, patient_name, patient_address,
                 prescriber_name, prescriber_registration, issued_on, notes, created_by, created_at, updated_at)
             VALUES ({tenant_id}, {branch_id}, {number}, {status}, {input.patient_name},
                 {input.patient_address}, {input.prescriber_name}, {input.prescriber_registration}, {input.issued_on}, {input.notes}, {tenancy.user_id}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        for item in &input.items {
            db::query!(
                "INSERT INTO prescription_items (tenant_id, prescription_id, medicine_id, quantity, dispensed, dosage)
                 VALUES ({tenant_id}, {id}, {item.medicine_id}, {item.quantity}, 0, {item.dosage})"
            )
            .insert()
            .await?;
        }
        audit::record(
            tenancy
                .event("prescription.recorded")
                .branch(branch_id)
                .target("prescription", id)
                .details(json!({ "number": number })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    /// Whether the record matches the original and may be dispensed.
    verify: bool,
}

pub async fn decide(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Decision>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PrescriptionsVerify)?);
    let status = if input.verify {
        PrescriptionStatus::Verified
    } else {
        PrescriptionStatus::Rejected
    };

    db::transaction(async |_| {
        let current = db::query!(
            "SELECT status FROM prescriptions
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
        )
        .scalar::<PrescriptionStatus>()
        .await?
        .or_abort(404)?;
        // A verified one can still be withdrawn, which stops further dispensing...
        if current == PrescriptionStatus::Rejected || current == status {
            laravel::abort!(409, "This prescription was already decided.");
        }

        let now = laravel::now();
        db::query!(
            "UPDATE prescriptions
             SET status = {status}, decided_by = {tenancy.user_id}, decided_at = {now}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event(if input.verify {
                    "prescription.verified"
                } else {
                    "prescription.rejected"
                })
                .branch(branch_id)
                .target("prescription", id),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
