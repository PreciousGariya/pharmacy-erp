use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Bucket, MovementKind, Place, Source, lock_batches, relocate};
use crate::modules::batches::{BatchStatus, days_after};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, warehouse};
use crate::shared::contains;

const PER_PAGE: i64 = 50;

#[laravel::query]
pub struct BalanceFilter {
    search: Option<String>,
    bucket: Option<Bucket>,
    /// Only batches that expire within this many days, or already did.
    expiring_in: Option<i32>,
    offset: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Balance {
    batch_id: i64,
    medicine_id: i64,
    medicine: String,
    base_unit: String,
    batch_no: String,
    expires_on: Date,
    batch_status: BatchStatus,
    location_id: i64,
    location: String,
    bucket: Bucket,
    quantity: i64,
    reserved: i64,
}

pub async fn balances(tenancy: Tenancy, Query(filter): Query<BalanceFilter>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryView)?);
    let term = filter.search.as_deref().unwrap_or("").trim();
    let like = contains(term);
    let until = match filter.expiring_in {
        Some(days) => Some(days_after(tenancy.today()?, days.clamp(0, 3650))?),
        None => None,
    };
    let (bucket, now) = (filter.bucket, laravel::now());
    let (offset, limit) = (filter.offset.unwrap_or(0).max(0), PER_PAGE + 1);

    let mut rows = db::query!(
        "SELECT s.batch_id, b.medicine_id, m.name AS medicine, u.name AS base_unit, b.batch_no, b.expires_on,
             b.status AS batch_status, s.location_id, l.code AS location, s.bucket, s.quantity,
             CAST(IF(s.bucket = 'saleable', COALESCE((
                 SELECT SUM(r.quantity) FROM stock_reservations r
                 WHERE r.batch_id = s.batch_id AND r.location_id = s.location_id AND r.expires_at > {now}
             ), 0), 0) AS SIGNED) AS reserved
         FROM stock_balances s
         JOIN medicine_batches b ON b.id = s.batch_id
         JOIN medicines m ON m.id = b.medicine_id
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         JOIN locations l ON l.id = s.location_id
         WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.quantity > 0
           AND ({bucket} IS NULL OR s.bucket = {bucket}) AND ({until} IS NULL OR b.expires_on <= {until})
           AND (m.name LIKE {like} OR b.batch_no LIKE {like} OR m.sku LIKE {like})
         ORDER BY m.name, b.expires_on, s.id LIMIT {limit} OFFSET {offset}"
    )
    .select_as::<Balance>()
    .await?;
    let next = (rows.len() as i64 == limit).then_some(offset + PER_PAGE);
    rows.truncate(PER_PAGE as usize);

    Ok(Json(
        json!({ "data": rows, "next_offset": next, "today": tenancy.today()? }),
    ))
}

#[laravel::query]
pub struct MovementFilter {
    batch_id: i64,
    before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Movement {
    id: i64,
    location: String,
    bucket: Bucket,
    quantity: i64,
    kind: MovementKind,
    reference_type: String,
    reference_id: Option<i64>,
    actor_user_id: i64,
    reason: Option<String>,
    created_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit_cost: Option<Decimal>,
}

/// The history of a batch in this branch, newest first.
pub async fn movements(tenancy: Tenancy, Query(filter): Query<MovementFilter>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryView)?);
    let see_cost = tenancy.can_in(Permission::FinanceCostView, branch_id);
    let (before, limit) = (filter.before.unwrap_or(i64::MAX), PER_PAGE + 1);
    let mut rows = db::query!(
        "SELECT v.id, l.code AS location, v.bucket, v.quantity, v.kind, v.reference_type, v.reference_id,
             v.actor_user_id, v.reason, v.created_at, IF({see_cost}, c.unit_cost, NULL) AS unit_cost
         FROM stock_movements v
         JOIN locations l ON l.id = v.location_id
         LEFT JOIN cost_layers c ON c.id = v.cost_layer_id
         WHERE v.tenant_id = {tenant_id} AND v.branch_id = {branch_id} AND v.batch_id = {filter.batch_id}
           AND v.id < {before}
         ORDER BY v.id DESC LIMIT {limit}"
    )
    .select_as::<Movement>()
    .await?;
    let more = rows.len() as i64 == limit;
    rows.truncate(PER_PAGE as usize);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({ "data": rows, "next_before": next })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct MoveInput {
    batch_id: i64,
    from_location_id: i64,
    from_bucket: Bucket,
    to_location_id: i64,
    to_bucket: Bucket,
    #[validate(min_value(1), max_value(1_000_000_000))]
    quantity: i64,
    #[validate(required, max_length(500))]
    reason: String,
}

/// Moves stock within the branch. Making held stock saleable again takes an approver.
pub async fn move_stock(tenancy: Tenancy, Valid(input): Valid<MoveInput>) -> laravel::Result<StatusCode> {
    let releases = input.to_bucket == Bucket::Saleable && input.from_bucket != Bucket::Saleable;
    let (tenant_id, branch_id) = (
        tenancy.tenant_id,
        tenancy.here(if releases {
            Permission::InventoryApprove
        } else {
            Permission::InventoryAdjust
        })?,
    );
    if (input.from_location_id, input.from_bucket) == (input.to_location_id, input.to_bucket) {
        invalid!(to_location_id => "Choose another location or state.");
    }

    db::transaction(async |_| {
        lock_batches(tenant_id, &[input.batch_id]).await?;
        warehouse::active(tenant_id, branch_id, input.to_location_id).await?;
        let place = |location_id, bucket| Place {
            branch_id,
            location_id,
            batch_id: input.batch_id,
            bucket,
        };
        let source = Source {
            tenant_id,
            actor_user_id: tenancy.user_id,
            kind: MovementKind::Move,
            reference_type: "move",
            reference_id: None,
            line: 0,
            reason: Some(&input.reason),
        };
        relocate(
            &source,
            place(input.from_location_id, input.from_bucket),
            place(input.to_location_id, input.to_bucket),
            input.quantity,
        )
        .await?;
        audit::record(
            tenancy
                .event("stock.moved")
                .branch(branch_id)
                .target("batch", input.batch_id)
                .details(json!({
                    "from": [json!(input.from_location_id), json!(input.from_bucket)],
                    "to": [json!(input.to_location_id), json!(input.to_bucket)],
                    "quantity": input.quantity, "reason": input.reason,
                })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Compares balances, movements and cost layers. An empty list is the expected answer.
pub async fn reconciliation(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    tenancy.require(Permission::InventoryApprove)?;

    Ok(Json(json!({ "data": super::reconcile(tenancy.tenant_id).await? })))
}
