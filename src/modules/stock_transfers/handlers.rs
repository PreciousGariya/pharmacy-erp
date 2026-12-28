use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::TransferStatus;
use crate::modules::accounting::{self, Account, Entry, credit, debit};
use crate::modules::inventory::{
    Bucket, MovementKind, Place, Source, issue, lock_batches, lock_medicines, pick, receive, saleable_lots,
};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, warehouse};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::sequences;

#[derive(Clone, Copy, db::FromRow)]
struct Transfer {
    from_branch_id: i64,
    to_branch_id: i64,
    status: TransferStatus,
    requested_by: i64,
}

/// Locks a transfer to or from the selected branch.
async fn lock(tenant_id: i64, branch_id: i64, id: i64) -> laravel::Result<Transfer> {
    db::query!(
        "SELECT from_branch_id, to_branch_id, status, requested_by FROM transfers
         WHERE tenant_id = {tenant_id} AND id = {id} AND {branch_id} IN (from_branch_id, to_branch_id) FOR UPDATE"
    )
    .select_one_as::<Transfer>()
    .await?
    .or_abort(404)
}

fn expect(transfer: Transfer, status: TransferStatus) -> laravel::Result<()> {
    if transfer.status != status {
        laravel::abort!(409, "The transfer isn't in a state that allows this.");
    }

    Ok(())
}

#[laravel::input]
#[derive(Serialize)]
pub struct ItemInput {
    medicine_id: i64,
    /// Base units.
    #[validate(min_value(1), max_value(1_000_000_000))]
    quantity: i64,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewTransfer {
    from_branch_id: i64,
    #[validate(max_length(500))]
    notes: Option<String>,
    #[validate(min_items(1), max_items(500))]
    items: Vec<ItemInput>,
}

/// Asks another branch for stock.
pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewTransfer>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryAdjust)?);

    let id = once(&tenancy, "transfer", &key, &input, async {
        let sender = db::query!(
            "SELECT id FROM branches WHERE tenant_id = {tenant_id} AND id = {input.from_branch_id} AND status = 'active'"
        )
        .scalar::<i64>()
        .await?;
        if sender.is_none() || input.from_branch_id == branch_id {
            invalid!(from_branch_id => "Choose another active branch.");
        }

        let number = sequences::next(tenant_id, branch_id, "TR", tenancy.today()?).await?;
        let (status, now) = (TransferStatus::Requested, laravel::now());
        let id = db::query!(
            "INSERT INTO transfers (tenant_id, from_branch_id, to_branch_id, number, status, notes, requested_by,
                 created_at, updated_at)
             VALUES ({tenant_id}, {input.from_branch_id}, {branch_id}, {number}, {status}, {input.notes},
                 {tenancy.user_id}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        for item in &input.items {
            let inserted = db::query!(
                "INSERT INTO transfer_items (tenant_id, transfer_id, medicine_id, quantity)
                 VALUES ({tenant_id}, {id}, {item.medicine_id}, {item.quantity})"
            )
            .insert()
            .await;
            match inserted {
                Err(error) if db::is_unique_violation(&error) => invalid!(items => "List each medicine once."),
                Err(error) if db::is_foreign_key_violation(&error) => invalid!(items => "Choose a medicine."),
                other => other?,
            };
        }
        audit::record(
            tenancy
                .event("transfer.requested")
                .branch(branch_id)
                .target("transfer", id)
                .details(json!({ "number": number, "transfer": input })),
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
    approve: bool,
}

/// The sending branch agrees to send, or not.
pub async fn decide(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Decision>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryApprove)?);

    db::transaction(async |_| {
        let transfer = lock(tenant_id, branch_id, id).await?;
        laravel::abort_unless(transfer.from_branch_id == branch_id, 403)?;
        expect(transfer, TransferStatus::Requested)?;
        if input.approve && transfer.requested_by == tenancy.user_id {
            laravel::abort!(403, "Someone else must approve what you requested.");
        }
        let status = if input.approve {
            TransferStatus::Approved
        } else {
            TransferStatus::Rejected
        };
        let now = laravel::now();
        db::query!(
            "UPDATE transfers SET status = {status}, decided_by = {tenancy.user_id}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event("transfer.decided")
                .branch(branch_id)
                .target("transfer", id)
                .details(json!({ "status": status })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Takes the goods out of the sending branch, first expiry first.
pub async fn dispatch(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryAdjust)?);

    db::transaction(async |_| {
        let items = db::query!(
            "SELECT medicine_id, quantity FROM transfer_items
             WHERE tenant_id = {tenant_id} AND transfer_id = {id} ORDER BY id"
        )
        .select_as::<(i64, i64)>()
        .await?;
        let medicine_ids: Vec<_> = items.iter().map(|(medicine_id, _)| *medicine_id).collect();
        lock_medicines(tenant_id, &medicine_ids).await?;
        let transfer = lock(tenant_id, branch_id, id).await?;
        laravel::abort_unless(transfer.from_branch_id == branch_id, 403)?;
        expect(transfer, TransferStatus::Approved)?;

        let mut lots = saleable_lots(tenant_id, branch_id, &medicine_ids, tenancy.today()?, None).await?;
        let mut value = Decimal::from(0);
        for (medicine_id, quantity) in items {
            let Some(picked) = pick(&mut lots, medicine_id, None, quantity) else {
                laravel::abort!(409, "There isn't enough saleable stock for this transfer.");
            };
            for (line, (lot, quantity)) in picked.into_iter().enumerate() {
                let source = Source {
                    tenant_id,
                    actor_user_id: tenancy.user_id,
                    kind: MovementKind::TransferOut,
                    reference_type: "transfer",
                    reference_id: Some(id),
                    line: line as i64,
                    reason: None,
                };
                let place = Place {
                    branch_id,
                    location_id: lot.location_id,
                    batch_id: lot.batch_id,
                    bucket: Bucket::Saleable,
                };
                for issued in issue(&source, place, quantity).await? {
                    value += &issued.unit_cost * &Decimal::from(issued.quantity);
                    db::query!(
                        "INSERT INTO transfer_lots (tenant_id, transfer_id, batch_id, quantity, unit_cost, received)
                         VALUES ({tenant_id}, {id}, {lot.batch_id}, {issued.quantity}, {issued.unit_cost}, 0)"
                    )
                    .insert()
                    .await?;
                }
            }
        }

        book(
            &tenancy,
            branch_id,
            "transfer",
            id,
            Account::GoodsInTransit,
            Account::Stock,
            value,
        )
        .await?;

        let (status, now) = (TransferStatus::Dispatched, laravel::now());
        db::query!(
            "UPDATE transfers SET status = {status}, dispatched_by = {tenancy.user_id}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event("transfer.dispatched")
                .branch(branch_id)
                .target("transfer", id),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[derive(Serialize)]
pub struct ArrivedInput {
    lot_id: i64,
    /// Base units that arrived now.
    #[validate(min_value(1), max_value(1_000_000_000))]
    quantity: i64,
    /// Goods that arrived broken go to `quarantine` or `damaged`.
    bucket: Bucket,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Arrival {
    location_id: i64,
    #[validate(min_items(1), max_items(500))]
    lots: Vec<ArrivedInput>,
}

#[derive(db::FromRow)]
struct TransferLot {
    id: i64,
    batch_id: i64,
    unit_cost: Decimal,
    /// Still in transit.
    remaining: i64,
}

async fn lots(tenant_id: i64, id: i64) -> laravel::Result<Vec<TransferLot>> {
    db::query!(
        "SELECT id, batch_id, unit_cost, quantity - received AS remaining FROM transfer_lots
         WHERE tenant_id = {tenant_id} AND transfer_id = {id} ORDER BY id FOR UPDATE"
    )
    .select_as::<TransferLot>()
    .await
}

/// Takes in all or part of what was sent. The transfer closes with its last unit.
pub async fn receive_goods(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Params(id): Params<i64>,
    Valid(input): Valid<Arrival>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryAdjust)?);

    let receipt_id = once(&tenancy, "transfer_receipt", &key, &(id, &input), async {
        let batch_ids = db::query!(
            "SELECT DISTINCT batch_id FROM transfer_lots WHERE tenant_id = {tenant_id} AND transfer_id = {id}"
        )
        .select_as::<i64>()
        .await?;
        lock_batches(tenant_id, &batch_ids).await?;
        let transfer = lock(tenant_id, branch_id, id).await?;
        laravel::abort_unless(transfer.to_branch_id == branch_id, 403)?;
        expect(transfer, TransferStatus::Dispatched)?;
        warehouse::active(tenant_id, branch_id, input.location_id).await?;

        let now = laravel::now();
        let receipt_id = db::query!(
            "INSERT INTO transfer_receipts (tenant_id, transfer_id, received_by, created_at)
             VALUES ({tenant_id}, {id}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        let mut lots = lots(tenant_id, id).await?;
        let mut value = Decimal::from(0);
        for (line, arrived) in input.lots.iter().enumerate() {
            let Some(lot) = lots.iter_mut().find(|lot| lot.id == arrived.lot_id) else {
                invalid!(lots => "Choose goods of this transfer.")
            };
            if arrived.quantity > lot.remaining {
                laravel::abort!(409, "This is more than is still in transit.");
            }
            lot.remaining -= arrived.quantity;
            db::query!("UPDATE transfer_lots SET received = received + {arrived.quantity} WHERE id = {lot.id}")
                .update()
                .await?;
            let source = Source {
                tenant_id,
                actor_user_id: tenancy.user_id,
                kind: MovementKind::TransferIn,
                reference_type: "transfer_receipt",
                reference_id: Some(receipt_id),
                line: line as i64,
                reason: None,
            };
            let place = Place {
                branch_id,
                location_id: input.location_id,
                batch_id: lot.batch_id,
                bucket: arrived.bucket,
            };
            receive(&source, place, arrived.quantity, &lot.unit_cost).await?;
            value += &lot.unit_cost * &Decimal::from(arrived.quantity);
        }
        book(
            &tenancy,
            branch_id,
            "transfer_receipt",
            receipt_id,
            Account::Stock,
            Account::GoodsInTransit,
            value,
        )
        .await?;

        if lots.iter().all(|lot| lot.remaining == 0) {
            close(&tenancy, id, None).await?;
        }
        audit::record(
            tenancy
                .event("transfer.received")
                .branch(branch_id)
                .target("transfer", id)
                .details(json!({ "receipt_id": receipt_id, "arrival": input })),
        )
        .await?;

        Ok(receipt_id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": receipt_id } }))))
}

/// Books the value of goods on their way from one account to another.
async fn book(
    tenancy: &Tenancy,
    branch_id: i64,
    reference_type: &'static str,
    id: i64,
    to: Account,
    from: Account,
    value: Decimal,
) -> laravel::Result<()> {
    let value = value.round(2);
    let entry = Entry {
        tenant_id: tenancy.tenant_id,
        branch_id,
        posted_by: Some(tenancy.user_id),
        date: tenancy.today()?,
        reference_type,
        reference_id: Some(id),
        narration: match reference_type {
            "transfer" => "Goods sent to another branch",
            "transfer_receipt" => "Goods received from another branch",
            _ => "Goods lost between branches",
        },
    };
    accounting::post(entry, &[debit(to, &value), credit(from, &value)]).await?;

    Ok(())
}

async fn close(tenancy: &Tenancy, id: i64, reason: Option<&str>) -> laravel::Result<()> {
    let (tenant_id, status, now) = (tenancy.tenant_id, TransferStatus::Closed, laravel::now());
    db::query!(
        "UPDATE transfers SET status = {status}, closed_by = {tenancy.user_id}, close_reason = {reason}, updated_at = {now}
         WHERE tenant_id = {tenant_id} AND id = {id}"
    )
    .update()
    .await?;

    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Shortage {
    #[validate(required, max_length(500))]
    reason: String,
}

/// Gives up on what never arrived. An approver of the sending branch accepts the loss.
pub async fn close_short(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Shortage>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryApprove)?);

    db::transaction(async |_| {
        let transfer = lock(tenant_id, branch_id, id).await?;
        laravel::abort_unless(transfer.from_branch_id == branch_id, 403)?;
        expect(transfer, TransferStatus::Dispatched)?;
        let lots = lots(tenant_id, id).await?;
        let value = lots.iter().fold(Decimal::from(0), |sum, lot| {
            sum + &lot.unit_cost * &Decimal::from(lot.remaining)
        });
        book(
            &tenancy,
            branch_id,
            "transfer_loss",
            id,
            Account::StockDifferences,
            Account::GoodsInTransit,
            value,
        )
        .await?;
        let missing: Vec<_> = lots
            .iter()
            .filter(|lot| lot.remaining > 0)
            .map(|lot| json!({ "batch_id": lot.batch_id, "quantity": lot.remaining, "unit_cost": lot.unit_cost }))
            .collect();
        close(&tenancy, id, Some(&input.reason)).await?;
        audit::record(
            tenancy
                .event("transfer.closed_short")
                .branch(branch_id)
                .target("transfer", id)
                .details(json!({ "reason": input.reason, "missing": missing })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    number: String,
    status: TransferStatus,
    from_branch_id: i64,
    from_branch: String,
    to_branch_id: i64,
    to_branch: String,
    notes: Option<String>,
    close_reason: Option<String>,
    requested_by: i64,
    created_at: Timestamp,
}

#[derive(Serialize, db::FromRow)]
struct ItemRow {
    #[serde(skip)]
    transfer_id: i64,
    medicine: String,
    base_unit: String,
    quantity: i64,
}

#[derive(Serialize, db::FromRow)]
struct LotRow {
    id: i64,
    #[serde(skip)]
    transfer_id: i64,
    medicine: String,
    batch_no: String,
    quantity: i64,
    received: i64,
}

#[laravel::query]
pub struct Page {
    before: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryView)?);
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT t.id, t.number, t.status, t.from_branch_id, f.name AS from_branch, t.to_branch_id, d.name AS to_branch,
             t.notes, t.close_reason, t.requested_by, t.created_at
         FROM transfers t
         JOIN branches f ON f.id = t.from_branch_id
         JOIN branches d ON d.id = t.to_branch_id
         WHERE t.tenant_id = {tenant_id} AND {branch_id} IN (t.from_branch_id, t.to_branch_id) AND t.id < {before}
         ORDER BY t.id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let (items, lots) = if ids.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        (
            db::query!(
                "SELECT i.transfer_id, m.name AS medicine, u.name AS base_unit, i.quantity
                 FROM transfer_items i
                 JOIN medicines m ON m.id = i.medicine_id
                 JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
                 WHERE i.tenant_id = {tenant_id} AND i.transfer_id IN ({...ids}) ORDER BY i.id"
            )
            .select_as::<ItemRow>()
            .await?,
            db::query!(
                "SELECT l.id, l.transfer_id, m.name AS medicine, b.batch_no, l.quantity, l.received
                 FROM transfer_lots l
                 JOIN medicine_batches b ON b.id = l.batch_id
                 JOIN medicines m ON m.id = b.medicine_id
                 WHERE l.tenant_id = {tenant_id} AND l.transfer_id IN ({...ids}) ORDER BY l.id"
            )
            .select_as::<LotRow>()
            .await?,
        )
    };
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["items"] = json!(
                items
                    .iter()
                    .filter(|item| item.transfer_id == row.id)
                    .collect::<Vec<_>>()
            );
            value["lots"] = json!(lots.iter().filter(|lot| lot.transfer_id == row.id).collect::<Vec<_>>());
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}

/// The other branches to ask for stock. Their names are known to everyone who works with stock.
pub async fn senders(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryView)?);
    let branches = db::query!(
        "SELECT id, name FROM branches
         WHERE tenant_id = {tenant_id} AND id <> {branch_id} AND status = 'active' ORDER BY name"
    )
    .select_as::<(i64, String)>()
    .await?;
    let data: Vec<_> = branches
        .iter()
        .map(|(id, name)| json!({ "id": id, "name": name }))
        .collect();

    Ok(Json(json!({ "data": data })))
}
