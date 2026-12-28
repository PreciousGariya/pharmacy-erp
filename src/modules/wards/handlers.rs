use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{RequestStatus, WardStatus};
use crate::modules::accounting::{self, Account, Entry, credit, debit};
use crate::modules::inventory::{
    Bucket, MovementKind, Place, Source, issue, lock_batches, lock_medicines, pick, restore, saleable_lots,
};
use crate::modules::medicines::Classification;
use crate::modules::rbac::Permission;
use crate::modules::saas::{self, Feature};
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, compliance, medicines, prescriptions};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::{money, sequences};

const EITHER: &[Permission] = &[Permission::WardRequest, Permission::WardIssue];
const ISSUE: &str = "ward_issue";

#[derive(Serialize, db::FromRow)]
struct Ward {
    id: i64,
    name: String,
    status: WardStatus,
}

pub async fn wards(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(EITHER)?);
    let rows = db::query!(
        "SELECT id, name, status FROM wards WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} ORDER BY name"
    )
    .select_as::<Ward>()
    .await?;

    Ok(Json(json!({ "data": rows })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct WardInput {
    #[validate(required, max_length(100))]
    name: String,
    status: WardStatus,
}

pub async fn store_ward(
    tenancy: Tenancy,
    Valid(input): Valid<WardInput>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::WardIssue)?);
    saas::require(tenant_id, Feature::Hospital).await?;

    let id = db::transaction(async |_| {
        let now = laravel::now();
        let inserted = db::query!(
            "INSERT INTO wards (tenant_id, branch_id, name, status, created_at, updated_at)
             VALUES ({tenant_id}, {branch_id}, {input.name}, {input.status}, {now}, {now})"
        )
        .insert_returning_id()
        .await;
        let id = match inserted {
            Err(error) if db::is_unique_violation(&error) => invalid!(name => "This branch already has this ward."),
            other => other?.or_abort(500)?,
        };
        audit::record(
            tenancy
                .event("ward.created")
                .branch(branch_id)
                .target("ward", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

pub async fn update_ward(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<WardInput>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::WardIssue)?);

    db::transaction(async |_| {
        db::query!(
            "SELECT id FROM wards WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
        let now = laravel::now();
        let updated = db::query!(
            "UPDATE wards SET name = {input.name}, status = {input.status}, updated_at = {now} WHERE id = {id}"
        )
        .update()
        .await;
        match updated {
            Err(error) if db::is_unique_violation(&error) => invalid!(name => "This branch already has this ward."),
            other => other?,
        };
        audit::record(
            tenancy
                .event("ward.updated")
                .branch(branch_id)
                .target("ward", id)
                .details(json!(input)),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[derive(Serialize)]
pub struct ItemInput {
    medicine_id: i64,
    /// Base units.
    #[validate(min_value(1), max_value(1_000_000))]
    quantity: i64,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewRequest {
    ward_id: i64,
    #[validate(max_length(500))]
    notes: Option<String>,
    #[validate(min_items(1), max_items(100))]
    items: Vec<ItemInput>,
}

pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewRequest>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::WardRequest)?);
    let today = tenancy.today()?;

    let id = once(&tenancy, "ward_request", &key, &input, async {
        let status = db::query!(
            "SELECT status FROM wards WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {input.ward_id}"
        )
        .scalar::<WardStatus>()
        .await?;
        if status != Some(WardStatus::Active) {
            invalid!(ward_id => "Choose an active ward.");
        }
        let ids: Vec<_> = input.items.iter().map(|item| item.medicine_id).collect();
        let medicines = medicines::find(tenant_id, &ids).await?;
        for item in &input.items {
            let Some(medicine) = medicines.iter().find(|medicine| medicine.id == item.medicine_id) else {
                invalid!(items => "Choose a medicine.")
            };
            if prescriptions::needed(medicine) || medicine.classification == Classification::Unclassified {
                invalid!(items => format!("{} needs an order for one patient.", medicine.name));
            }
        }

        let number = sequences::next(tenant_id, branch_id, "WR", today).await?;
        let (status, now) = (RequestStatus::Requested, laravel::now());
        let id = db::query!(
            "INSERT INTO ward_requests (tenant_id, branch_id, ward_id, number, status, notes, requested_by, created_at,
                 updated_at)
             VALUES ({tenant_id}, {branch_id}, {input.ward_id}, {number}, {status}, {input.notes}, {tenancy.user_id},
                 {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        for item in &input.items {
            let inserted = db::query!(
                "INSERT INTO ward_request_items (tenant_id, ward_request_id, medicine_id, quantity)
                 VALUES ({tenant_id}, {id}, {item.medicine_id}, {item.quantity})"
            )
            .insert()
            .await;
            match inserted {
                Err(error) if db::is_unique_violation(&error) => invalid!(items => "List each medicine once."),
                other => other?,
            };
        }
        audit::record(
            tenancy
                .event("ward_request.created")
                .branch(branch_id)
                .target("ward_request", id)
                .details(json!({ "number": number, "request": input })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[derive(Serialize)]
pub struct IssueLine {
    item_id: i64,
    /// Base units. May be less than was asked for.
    #[validate(min_value(1), max_value(1_000_000))]
    quantity: i64,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Decision {
    /// What to issue. Rejects the request without lines.
    #[validate(max_items(100))]
    lines: Vec<IssueLine>,
    #[validate(max_length(500))]
    reason: Option<String>,
}

/// Issues the goods, first expiry first, or rejects the request.
pub async fn decide(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Decision>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::WardIssue)?);
    let today = tenancy.today()?;
    if input.lines.is_empty() && input.reason.as_deref().unwrap_or("").trim().is_empty() {
        invalid!(reason => "Say why nothing is issued.");
    }

    db::transaction(async |_| {
        let items = db::query!(
            "SELECT id, medicine_id, quantity FROM ward_request_items
             WHERE tenant_id = {tenant_id} AND ward_request_id = {id}"
        )
        .select_as::<(i64, i64, i64)>()
        .await?;
        let medicine_ids: Vec<_> = items.iter().map(|(_, medicine_id, _)| *medicine_id).collect();
        lock_medicines(tenant_id, &medicine_ids).await?;
        let (status, requested_by, number) = db::query!(
            "SELECT status, requested_by, number FROM ward_requests
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
        )
        .select_one_as::<(RequestStatus, i64, String)>()
        .await?
        .or_abort(404)?;
        if status != RequestStatus::Requested {
            laravel::abort!(409, "This request was already decided.");
        }
        if requested_by == tenancy.user_id {
            laravel::abort!(403, "Someone else must decide on what you requested.");
        }

        let mut cost = money::zero();
        if !input.lines.is_empty() {
            compliance::standing(tenant_id, branch_id, today).await?.check()?;
        }
        let mut lots = saleable_lots(tenant_id, branch_id, &medicine_ids, today, None).await?;
        let mut done = Vec::new();
        for line in &input.lines {
            let Some((item_id, medicine_id, asked)) = items.iter().find(|(item_id, ..)| *item_id == line.item_id)
            else {
                invalid!(lines => "Choose lines of this request.")
            };
            if done.contains(item_id) || line.quantity > *asked {
                invalid!(lines => "Issue each line once, and no more than was asked for.");
            }
            done.push(*item_id);
            let Some(picked) = pick(&mut lots, *medicine_id, None, line.quantity) else {
                laravel::abort!(409, "There isn't enough saleable stock for this request.");
            };
            for (lot, quantity) in picked {
                let place = Place {
                    branch_id,
                    location_id: lot.location_id,
                    batch_id: lot.batch_id,
                    bucket: Bucket::Saleable,
                };
                cost += issue_lot(&tenancy, id, place, quantity).await?;
            }
        }
        let narration = format!("Goods for ward request {number}");
        book(&tenancy, branch_id, ISSUE, id, &narration, &cost).await?;

        let status = if input.lines.is_empty() {
            RequestStatus::Rejected
        } else {
            RequestStatus::Issued
        };
        let now = laravel::now();
        db::query!(
            "UPDATE ward_requests SET status = {status}, decision_reason = {input.reason},
                 decided_by = {tenancy.user_id}, decided_at = {now}, updated_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event("ward_request.decided")
                .branch(branch_id)
                .target("ward_request", id)
                .details(json!({ "status": status, "decision": input })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

async fn issue_lot(tenancy: &Tenancy, request_id: i64, place: Place, quantity: i64) -> laravel::Result<Decimal> {
    let (tenant_id, now, zero) = (tenancy.tenant_id, laravel::now(), money::zero());
    let line = db::query!(
        "INSERT INTO ward_movements (tenant_id, ward_request_id, batch_id, location_id, quantity, cost, created_by,
             created_at)
         VALUES ({tenant_id}, {request_id}, {place.batch_id}, {place.location_id}, {quantity}, {zero},
             {tenancy.user_id}, {now})"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)?;
    let source = Source {
        tenant_id,
        actor_user_id: tenancy.user_id,
        kind: MovementKind::WardIssue,
        reference_type: ISSUE,
        reference_id: Some(request_id),
        line,
        reason: None,
    };
    let mut cost = money::zero();
    for issued in issue(&source, place, quantity).await? {
        cost += &issued.unit_cost * &Decimal::from(issued.quantity);
    }
    let cost = cost.round(2);
    db::query!("UPDATE ward_movements SET cost = {cost} WHERE id = {line}")
        .update()
        .await?;

    Ok(cost)
}

/// Books goods to the wards, or with a cost below zero back from them.
async fn book(
    tenancy: &Tenancy,
    branch_id: i64,
    reference_type: &'static str,
    id: i64,
    narration: &str,
    cost: &Decimal,
) -> laravel::Result<()> {
    let entry = Entry {
        tenant_id: tenancy.tenant_id,
        branch_id,
        posted_by: Some(tenancy.user_id),
        date: tenancy.today()?,
        reference_type,
        reference_id: Some(id),
        narration,
    };
    accounting::post(
        entry,
        &[debit(Account::WardConsumption, cost), credit(Account::Stock, cost)],
    )
    .await?;

    Ok(())
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewReturn {
    /// The movement that issued the goods.
    movement_id: i64,
    /// Base units.
    #[validate(min_value(1), max_value(1_000_000))]
    quantity: i64,
    /// `quarantine` or `damaged`. Someone checks goods before they can be sold again.
    bucket: Bucket,
    #[validate(required, max_length(500))]
    reason: String,
}

/// Takes unused goods back at what they had cost.
pub async fn take_back(
    tenancy: Tenancy,
    Params(request_id): Params<i64>,
    key: IdempotencyKey,
    Valid(input): Valid<NewReturn>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::WardIssue)?);
    if input.bucket == Bucket::Saleable {
        invalid!(bucket => "Returned goods go to quarantine first.");
    }

    let id = once(&tenancy, "ward_return", &key, &json!([request_id, input]), async {
        let issued = db::query!(
            "SELECT v.batch_id, v.location_id, r.number FROM ward_movements v
             JOIN ward_requests r ON r.id = v.ward_request_id
             WHERE v.tenant_id = {tenant_id} AND r.branch_id = {branch_id} AND r.id = {request_id}
               AND v.id = {input.movement_id} AND v.issue_id IS NULL"
        )
        .select_one_as::<(i64, i64, String)>()
        .await?;
        let (batch_id, location_id, number) = issued.or_abort(404)?;
        lock_batches(tenant_id, &[batch_id]).await?;
        let updated = db::query!(
            "UPDATE ward_movements SET returned = returned + {input.quantity}
             WHERE id = {input.movement_id} AND returned + {input.quantity} <= quantity"
        )
        .update()
        .await?;
        if updated == 0 {
            laravel::abort!(409, "This is more than was issued and not yet returned.");
        }

        let (now, zero) = (laravel::now(), money::zero());
        let id = db::query!(
            "INSERT INTO ward_movements (tenant_id, ward_request_id, issue_id, batch_id, location_id, quantity, cost,
                 reason, created_by, created_at)
             VALUES ({tenant_id}, {request_id}, {input.movement_id}, {batch_id}, {location_id}, {input.quantity}, {zero},
                 {input.reason}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        let source = Source {
            tenant_id,
            actor_user_id: tenancy.user_id,
            kind: MovementKind::WardReturn,
            reference_type: "ward_return",
            reference_id: Some(id),
            line: 0,
            reason: Some(&input.reason),
        };
        let place = Place {
            branch_id,
            location_id,
            batch_id,
            bucket: input.bucket,
        };
        let cost = restore(&source, place, (ISSUE, request_id, input.movement_id), input.quantity).await?;
        db::query!("UPDATE ward_movements SET cost = {cost} WHERE id = {id}")
            .update()
            .await?;
        let narration = format!("Goods back from ward request {number}");
        book(&tenancy, branch_id, "ward_return", id, &narration, &(money::zero() - cost)).await?;
        audit::record(
            tenancy
                .event("ward_return.posted")
                .branch(branch_id)
                .target("ward_request", request_id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::query]
pub struct Page {
    before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    number: String,
    ward: String,
    status: RequestStatus,
    notes: Option<String>,
    decision_reason: Option<String>,
    requested_by: i64,
    requester: String,
    created_at: Timestamp,
}

#[derive(Serialize, db::FromRow)]
struct ItemRow {
    #[serde(skip)]
    ward_request_id: i64,
    id: i64,
    medicine: String,
    unit: String,
    quantity: i64,
}

#[derive(Serialize, db::FromRow)]
struct MovementRow {
    #[serde(skip)]
    ward_request_id: i64,
    id: i64,
    medicine: String,
    batch_no: String,
    unit: String,
    quantity: i64,
    returned: i64,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(EITHER)?);
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT r.id, r.number, w.name AS ward, r.status, r.notes, r.decision_reason, r.requested_by,
             u.name AS requester, r.created_at
         FROM ward_requests r JOIN wards w ON w.id = r.ward_id JOIN users u ON u.id = r.requested_by
         WHERE r.tenant_id = {tenant_id} AND r.branch_id = {branch_id} AND r.id < {before}
         ORDER BY r.id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);
    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    if ids.is_empty() {
        return Ok(Json(json!({ "data": [], "next_before": null })));
    }
    let items = db::query!(
        "SELECT i.ward_request_id, i.id, m.name AS medicine, u.name AS unit, i.quantity
         FROM ward_request_items i
         JOIN medicines m ON m.id = i.medicine_id
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         WHERE i.tenant_id = {tenant_id} AND i.ward_request_id IN ({...ids}) ORDER BY i.id"
    )
    .select_as::<ItemRow>()
    .await?;
    let movements = db::query!(
        "SELECT v.ward_request_id, v.id, m.name AS medicine, b.batch_no, u.name AS unit, v.quantity, v.returned
         FROM ward_movements v
         JOIN medicine_batches b ON b.id = v.batch_id
         JOIN medicines m ON m.id = b.medicine_id
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         WHERE v.tenant_id = {tenant_id} AND v.ward_request_id IN ({...ids}) AND v.issue_id IS NULL ORDER BY v.id"
    )
    .select_as::<MovementRow>()
    .await?;
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["items"] = json!(
                items
                    .iter()
                    .filter(|item| item.ward_request_id == row.id)
                    .collect::<Vec<_>>()
            );
            value["issued"] = json!(
                movements
                    .iter()
                    .filter(|movement| movement.ward_request_id == row.id)
                    .collect::<Vec<_>>()
            );
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}
