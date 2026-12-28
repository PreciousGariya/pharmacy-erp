//! Opening stock, corrections and counts. One person asks, another approves, and only then does stock change.
use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Bucket, MovementKind, Place, Source, issue, lock_batches, receive};
use crate::modules::accounting::{self, Account, Entry, credit, debit};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, warehouse};

const REFERENCE: &str = "stock_adjustment";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AdjustmentKind {
    /// Stock from before this system.
    Opening,
    Correction,
    Count,
    /// Goods destroyed because nobody may use them.
    Disposal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AdjustmentStatus {
    Submitted,
    Approved,
    Rejected,
}

#[laravel::input]
pub struct LineInput {
    pub batch_id: i64,
    pub bucket: Bucket,
    /// For a count: the base units found. Otherwise the base units to add or, below zero, remove.
    pub quantity: i64,
    /// For one base unit. Needed for opening stock.
    pub unit_cost: Option<Decimal>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewAdjustment {
    pub kind: AdjustmentKind,
    pub location_id: i64,
    #[validate(required, max_length(500))]
    pub reason: String,
    /// How, before whom and with which certificate goods are destroyed.
    #[validate(max_length(255))]
    pub method: Option<String>,
    #[validate(max_length(255))]
    pub witness: Option<String>,
    #[validate(max_length(100))]
    pub certificate: Option<String>,
    #[validate(min_items(1), max_items(500))]
    pub lines: Vec<LineInput>,
}

pub async fn store(tenancy: Tenancy, Valid(input): Valid<NewAdjustment>) -> laravel::Result<(StatusCode, Json<Value>)> {
    let permission = match input.kind {
        AdjustmentKind::Count => Permission::InventoryCount,
        _ => Permission::InventoryAdjust,
    };
    let branch_id = tenancy.here(permission)?;
    let id = db::transaction(async |_| submit(&tenancy, branch_id, &input).await).await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

/// Records what someone else must approve, and returns its ID. Call it in a transaction, after checking the permission.
pub async fn submit(tenancy: &Tenancy, branch_id: i64, input: &NewAdjustment) -> laravel::Result<i64> {
    let tenant_id = tenancy.tenant_id;
    for line in &input.lines {
        let valid = match input.kind {
            AdjustmentKind::Opening => line.quantity > 0 && line.unit_cost.is_some(),
            AdjustmentKind::Correction => line.quantity != 0,
            AdjustmentKind::Count => line.quantity >= 0,
            AdjustmentKind::Disposal => line.quantity < 0 && input.method.is_some(),
        };
        if !valid || line.quantity.abs() > 1_000_000_000 {
            invalid!(lines => "Check the quantities. Opening stock also needs a cost, and a disposal its method.");
        }
        if line
            .unit_cost
            .as_ref()
            .is_some_and(|cost| *cost < Decimal::from(0) || *cost != cost.round(6))
        {
            invalid!(lines => "A cost can't be negative or have more than 6 decimals.");
        }
    }

    let batch_ids: Vec<_> = input.lines.iter().map(|line| line.batch_id).collect();
    lock_batches(tenant_id, &batch_ids).await?;
    warehouse::active(tenant_id, branch_id, input.location_id).await?;
    if input.kind == AdjustmentKind::Disposal {
        let today = tenancy.today()?;
        let good = db::query!(
            "SELECT id FROM medicine_batches
             WHERE tenant_id = {tenant_id} AND id IN ({...batch_ids}) AND status = 'active' AND expires_on >= {today}"
        )
        .select_as::<i64>()
        .await?;
        if input
            .lines
            .iter()
            .any(|line| line.bucket == Bucket::Saleable && good.contains(&line.batch_id))
        {
            invalid!(lines => "Good stock can’t be destroyed. Move it to quarantine or damaged first.");
        }
    }

    let (status, now) = (AdjustmentStatus::Submitted, laravel::now());
    let id = db::query!(
        "INSERT INTO stock_adjustments (tenant_id, branch_id, location_id, kind, status, reason, method, witness,
             certificate, created_by, created_at, updated_at)
         VALUES ({tenant_id}, {branch_id}, {input.location_id}, {input.kind}, {status}, {input.reason},
             {input.method}, {input.witness}, {input.certificate}, {tenancy.user_id}, {now}, {now})"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)?;

    for line in &input.lines {
        let (mut expected, mut counted, mut quantity) = (None, None, line.quantity);
        if input.kind == AdjustmentKind::Count {
            let balance = db::query!(
                "SELECT quantity FROM stock_balances
                 WHERE tenant_id = {tenant_id} AND location_id = {input.location_id}
                   AND batch_id = {line.batch_id} AND bucket = {line.bucket} FOR SHARE"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            (expected, counted, quantity) = (Some(balance), Some(line.quantity), line.quantity - balance);
        }
        let inserted = db::query!(
            "INSERT INTO stock_adjustment_lines (tenant_id, adjustment_id, batch_id, bucket, expected, counted,
                 quantity, unit_cost)
             VALUES ({tenant_id}, {id}, {line.batch_id}, {line.bucket}, {expected}, {counted}, {quantity},
                 {line.unit_cost})"
        )
        .insert()
        .await;
        match inserted {
            Err(error) if db::is_unique_violation(&error) => invalid!(lines => "List each batch and state once."),
            other => other?,
        };
    }
    audit::record(
        tenancy
            .event("stock_adjustment.submitted")
            .branch(branch_id)
            .target(REFERENCE, id)
            .details(json!({ "kind": input.kind, "reason": input.reason, "lines": input.lines.len() })),
    )
    .await?;

    Ok(id)
}

#[derive(db::FromRow)]
struct Adjustment {
    branch_id: i64,
    location_id: i64,
    kind: AdjustmentKind,
    status: AdjustmentStatus,
    reason: String,
    created_by: i64,
}

#[derive(db::FromRow)]
struct Line {
    id: i64,
    batch_id: i64,
    bucket: Bucket,
    quantity: i64,
    unit_cost: Option<Decimal>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    approve: bool,
}

/// Approves or rejects. A count applies the difference it found, so sales made since then still count.
pub async fn decide(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Decision>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryApprove)?);

    db::transaction(async |_| {
        let lines = db::query!(
            "SELECT id, batch_id, bucket, quantity, unit_cost FROM stock_adjustment_lines
             WHERE tenant_id = {tenant_id} AND adjustment_id = {id} ORDER BY id"
        )
        .select_as::<Line>()
        .await?;
        let batch_ids: Vec<_> = lines.iter().map(|line| line.batch_id).collect();
        lock_batches(tenant_id, &batch_ids).await?;

        let adjustment = db::query!(
            "SELECT branch_id, location_id, kind, status, reason, created_by FROM stock_adjustments
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
        )
        .select_one_as::<Adjustment>()
        .await?
        .or_abort(404)?;
        if adjustment.status != AdjustmentStatus::Submitted {
            laravel::abort!(409, "Someone already decided on this.");
        }
        if input.approve && adjustment.created_by == tenancy.user_id {
            laravel::abort!(403, "Someone else must approve what you submitted.");
        }

        if input.approve {
            let mut value = Decimal::from(0);
            for line in &lines {
                value += post(&tenancy, id, &adjustment, line).await?;
            }
            let value = value.round(2);
            let entry = Entry {
                tenant_id,
                branch_id,
                posted_by: Some(tenancy.user_id),
                date: tenancy.today()?,
                reference_type: REFERENCE,
                reference_id: Some(id),
                narration: &adjustment.reason,
            };
            let source = match adjustment.kind {
                AdjustmentKind::Opening => Account::OpeningBalance,
                _ => Account::StockDifferences,
            };
            accounting::post(entry, &[debit(Account::Stock, &value), credit(source, &value)]).await?;
        }

        let status = if input.approve {
            AdjustmentStatus::Approved
        } else {
            AdjustmentStatus::Rejected
        };
        let now = laravel::now();
        db::query!(
            "UPDATE stock_adjustments
             SET status = {status}, decided_by = {tenancy.user_id}, decided_at = {now}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event(if input.approve {
                    "stock_adjustment.approved"
                } else {
                    "stock_adjustment.rejected"
                })
                .branch(branch_id)
                .target(REFERENCE, id),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Moves the stock of a line and returns what it changed the stock's cost by.
async fn post(tenancy: &Tenancy, id: i64, adjustment: &Adjustment, line: &Line) -> laravel::Result<Decimal> {
    let source = Source {
        tenant_id: tenancy.tenant_id,
        actor_user_id: tenancy.user_id,
        kind: match adjustment.kind {
            AdjustmentKind::Opening => MovementKind::Opening,
            AdjustmentKind::Correction | AdjustmentKind::Count => MovementKind::Adjustment,
            AdjustmentKind::Disposal => MovementKind::Disposal,
        },
        reference_type: REFERENCE,
        reference_id: Some(id),
        line: line.id,
        reason: Some(&adjustment.reason),
    };
    let place = Place {
        branch_id: adjustment.branch_id,
        location_id: adjustment.location_id,
        batch_id: line.batch_id,
        bucket: line.bucket,
    };

    if line.quantity < 0 {
        let mut value = Decimal::from(0);
        for issued in issue(&source, place, -line.quantity).await? {
            value -= &issued.unit_cost * &Decimal::from(issued.quantity);
        }

        return Ok(value);
    }
    if line.quantity > 0 {
        let unit_cost = match &line.unit_cost {
            Some(cost) => cost.clone(),
            None => latest_cost(tenancy.tenant_id, line.batch_id).await?,
        };
        receive(&source, place, line.quantity, &unit_cost).await?;

        return Ok(&unit_cost * &Decimal::from(line.quantity));
    }

    Ok(Decimal::from(0))
}

/// What the batch last cost, for stock that turns up in a count.
async fn latest_cost(tenant_id: i64, batch_id: i64) -> laravel::Result<Decimal> {
    let cost = db::query!(
        "SELECT unit_cost FROM cost_layers WHERE tenant_id = {tenant_id} AND batch_id = {batch_id}
         ORDER BY id DESC LIMIT 1 FOR SHARE"
    )
    .scalar::<Decimal>()
    .await?;

    match cost {
        Some(cost) => Ok(cost),
        None => laravel::abort!(
            409,
            "This batch was never received, so its cost is unknown. Submit it with a cost."
        ),
    }
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    kind: AdjustmentKind,
    status: AdjustmentStatus,
    reason: String,
    method: Option<String>,
    witness: Option<String>,
    certificate: Option<String>,
    location: String,
    created_by: i64,
    decided_by: Option<i64>,
    created_at: Timestamp,
}

#[derive(Serialize, db::FromRow)]
struct LineRow {
    #[serde(skip)]
    adjustment_id: i64,
    medicine: String,
    base_unit: String,
    batch_no: String,
    bucket: Bucket,
    expected: Option<i64>,
    counted: Option<i64>,
    quantity: i64,
    #[serde(skip)]
    line_count: i64,
}

/// An imported opening stock has thousands of lines, so the list shows the first ones.
const FIRST_LINES: i64 = 20;

/// The lines numbered up to `most` of these adjustments, each with how many its adjustment has.
async fn lines(tenant_id: i64, ids: &[i64], most: i64) -> laravel::Result<Vec<LineRow>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    db::query!(
        "SELECT l.adjustment_id, m.name AS medicine, u.name AS base_unit, b.batch_no, l.bucket, l.expected, l.counted,
             l.quantity, l.line_count
         FROM (
             SELECT *, ROW_NUMBER() OVER (PARTITION BY adjustment_id ORDER BY id) AS position,
                 COUNT(*) OVER (PARTITION BY adjustment_id) AS line_count
             FROM stock_adjustment_lines WHERE tenant_id = {tenant_id} AND adjustment_id IN ({...ids})
         ) l
         JOIN medicine_batches b ON b.id = l.batch_id
         JOIN medicines m ON m.id = b.medicine_id
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         WHERE l.position <= {most} ORDER BY l.id"
    )
    .select_as::<LineRow>()
    .await
}

/// Every line of one adjustment.
pub async fn show_lines(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryView)?);
    db::query!(
        "SELECT id FROM stock_adjustments WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id}"
    )
    .scalar::<i64>()
    .await?
    .or_abort(404)?;

    Ok(Json(json!({ "data": lines(tenant_id, &[id], i64::MAX).await? })))
}

#[laravel::query]
pub struct Before {
    before: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Before>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryView)?);
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT a.id, a.kind, a.status, a.reason, a.method, a.witness, a.certificate, l.code AS location, a.created_by, a.decided_by, a.created_at
         FROM stock_adjustments a JOIN locations l ON l.id = a.location_id
         WHERE a.tenant_id = {tenant_id} AND a.branch_id = {branch_id} AND a.id < {before}
         ORDER BY a.id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let lines = lines(tenant_id, &ids, FIRST_LINES).await?;
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            let shown: Vec<_> = lines.iter().filter(|line| line.adjustment_id == row.id).collect();
            value["line_count"] = json!(shown.first().map_or(0, |line| line.line_count));
            value["lines"] = json!(shown);
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}
