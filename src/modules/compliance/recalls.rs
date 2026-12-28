//! What happens after a batch is recalled: where it came from, where it is, and who bought it.
use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::modules::audit;
use crate::modules::batches::BatchStatus;
use crate::modules::inventory::{Bucket, lock_batches};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RecallStatus {
    Open,
    /// Every pack is gone from the shelves.
    Completed,
    /// It was a mistake.
    Withdrawn,
}

/// Opens the recall of a batch. The caller has locked the medicine and marks the batch.
pub async fn open(tenancy: &Tenancy, batch_id: i64, reason: &str, notice: Option<&str>) -> laravel::Result<()> {
    let (tenant_id, status, now) = (tenancy.tenant_id, RecallStatus::Open, laravel::now());
    let opened = db::query!(
        "INSERT INTO recalls (tenant_id, batch_id, in_force_for, status, notice, reason, opened_by, created_at)
         VALUES ({tenant_id}, {batch_id}, {batch_id}, {status}, {notice}, {reason}, {tenancy.user_id}, {now})"
    )
    .insert_returning_id()
    .await;
    let id = match opened {
        Err(error) if db::is_unique_violation(&error) => laravel::abort!(409, "This batch is already recalled."),
        other => other?.or_abort(500)?,
    };

    audit::record(
        tenancy
            .event("recall.opened")
            .target("recall", id)
            .details(json!({ "batch_id": batch_id, "reason": reason, "notice": notice })),
    )
    .await
}

/// Whether the batch is under a recall, open or completed.
pub async fn is_in_force(tenant_id: i64, batch_id: i64) -> laravel::Result<bool> {
    let found =
        db::query!("SELECT id FROM recalls WHERE tenant_id = {tenant_id} AND in_force_for = {batch_id} FOR SHARE")
            .scalar::<i64>()
            .await?;

    Ok(found.is_some())
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    status: RecallStatus,
    batch_id: i64,
    medicine: String,
    base_unit: String,
    batch_no: String,
    expires_on: Date,
    notice: Option<String>,
    reason: String,
    outcome: Option<String>,
    opened_by: String,
    closed_by: Option<String>,
    created_at: Timestamp,
    closed_at: Option<Timestamp>,
}

async fn rows(tenant_id: i64, only: Option<i64>, before: i64) -> laravel::Result<Vec<Row>> {
    db::query!(
        "SELECT r.id, r.status, r.batch_id, m.name AS medicine, u.name AS base_unit, b.batch_no, b.expires_on, r.notice,
             r.reason, r.outcome, o.name AS opened_by, c.name AS closed_by, r.created_at, r.closed_at
         FROM recalls r
         JOIN medicine_batches b ON b.id = r.batch_id
         JOIN medicines m ON m.id = b.medicine_id
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         JOIN users o ON o.id = r.opened_by
         LEFT JOIN users c ON c.id = r.closed_by
         WHERE r.tenant_id = {tenant_id} AND ({only} IS NULL OR r.id = {only}) AND r.id < {before}
         ORDER BY r.id DESC LIMIT 51"
    )
    .select_as::<Row>()
    .await
}

#[laravel::query]
pub struct Page {
    before: Option<i64>,
}

/// Every branch must know of every recall.
pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::InventoryView)?;
    let mut rows = rows(tenancy.tenant_id, None, page.before.unwrap_or(i64::MAX)).await?;
    let more = rows.len() > 50;
    rows.truncate(50);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({ "data": rows, "next_before": next })))
}

#[derive(Serialize, db::FromRow)]
struct StockRow {
    #[serde(skip)]
    branch_id: i64,
    branch: String,
    location: String,
    bucket: Bucket,
    quantity: i64,
}

#[derive(Serialize, db::FromRow)]
struct ReceiptRow {
    #[serde(skip)]
    branch_id: i64,
    branch: String,
    number: String,
    supplier: String,
    received_on: Timestamp,
    quantity: i64,
    returned: i64,
}

#[derive(Serialize, db::FromRow)]
struct SaleRow {
    #[serde(skip)]
    branch_id: i64,
    branch: String,
    sale_id: i64,
    number: String,
    sold_on: Date,
    quantity: i64,
    returned: i64,
    customer_name: Option<String>,
    customer_phone: Option<String>,
}

#[derive(Serialize, db::FromRow)]
struct ActionRow {
    #[serde(skip)]
    branch_id: i64,
    branch: String,
    note: String,
    created_by: String,
    created_at: Timestamp,
}

const MOST_SALES: usize = 500;

/// Follows the batch through the branches the user may see.
///
/// shortcut: lists the newest 500 sales and says when there are more, page them when a batch sells more often.
pub async fn show(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::InventoryView)?;
    let tenant_id = tenancy.tenant_id;
    let recall = rows(tenant_id, Some(id), i64::MAX).await?.pop().or_abort(404)?;
    let batch_id = recall.batch_id;
    let sees = |branch_id: i64| tenancy.can_in(Permission::InventoryView, branch_id);

    let mut stock = db::query!(
        "SELECT s.branch_id, n.name AS branch, l.code AS location, s.bucket, s.quantity
         FROM stock_balances s
         JOIN branches n ON n.id = s.branch_id
         JOIN locations l ON l.id = s.location_id
         WHERE s.tenant_id = {tenant_id} AND s.batch_id = {batch_id} AND s.quantity > 0 ORDER BY n.name, l.code"
    )
    .select_as::<StockRow>()
    .await?;
    stock.retain(|row| sees(row.branch_id));
    let mut receipts = db::query!(
        "SELECT g.branch_id, n.name AS branch, g.number, p.name AS supplier, g.posted_at AS received_on,
             (i.quantity + i.free_quantity) * i.unit_quantity AS quantity, i.returned
         FROM goods_receipt_items i
         JOIN goods_receipts g ON g.id = i.goods_receipt_id
         JOIN suppliers p ON p.id = g.supplier_id
         JOIN branches n ON n.id = g.branch_id
         WHERE i.tenant_id = {tenant_id} AND i.batch_id = {batch_id} AND g.status = 'posted' ORDER BY i.id DESC"
    )
    .select_as::<ReceiptRow>()
    .await?;
    receipts.retain(|row| sees(row.branch_id));
    let mut sales = db::query!(
        "SELECT s.branch_id, n.name AS branch, s.id AS sale_id, s.number, s.sold_on, i.quantity, i.returned,
             s.customer_name, s.customer_phone
         FROM sale_items i
         JOIN sales s ON s.id = i.sale_id
         JOIN branches n ON n.id = s.branch_id
         WHERE i.tenant_id = {tenant_id} AND i.batch_id = {batch_id} ORDER BY i.id DESC LIMIT 501"
    )
    .select_as::<SaleRow>()
    .await?;
    let truncated = sales.len() > MOST_SALES;
    sales.truncate(MOST_SALES);
    sales.retain(|row| sees(row.branch_id));
    for sale in &mut sales {
        // Only those who deal with customers see who to call...
        if ![
            Permission::SalesReturn,
            Permission::SalesPost,
            Permission::PrescriptionsView,
        ]
        .iter()
        .any(|&permission| tenancy.can_in(permission, sale.branch_id))
        {
            (sale.customer_name, sale.customer_phone) = (None, None);
        }
    }
    let mut actions = db::query!(
        "SELECT a.branch_id, n.name AS branch, a.note, u.name AS created_by, a.created_at
         FROM recall_actions a
         JOIN branches n ON n.id = a.branch_id
         JOIN users u ON u.id = a.created_by
         WHERE a.tenant_id = {tenant_id} AND a.recall_id = {id} ORDER BY a.id"
    )
    .select_as::<ActionRow>()
    .await?;
    actions.retain(|row| sees(row.branch_id));

    let mut value = json!(recall);
    value["stock"] = json!(stock);
    value["in_transit"] = json!(in_transit(tenant_id, batch_id).await?);
    value["receipts"] = json!(receipts);
    value["sales"] = json!(sales);
    value["sales_truncated"] = json!(truncated);
    value["actions"] = json!(actions);

    Ok(Json(json!({ "data": value })))
}

/// Sent by one branch and not yet received by another.
async fn in_transit(tenant_id: i64, batch_id: i64) -> laravel::Result<i64> {
    let quantity = db::query!(
        "SELECT CAST(COALESCE(SUM(l.quantity - l.received), 0) AS SIGNED) FROM transfer_lots l
         JOIN transfers t ON t.id = l.transfer_id
         WHERE l.tenant_id = {tenant_id} AND l.batch_id = {batch_id} AND t.status = 'dispatched'"
    )
    .scalar::<i64>()
    .await?;

    Ok(quantity.unwrap_or(0))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewAction {
    #[validate(required, max_length(500))]
    note: String,
}

/// Writes down what the branch did, such as calling a buyer.
pub async fn store_action(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<NewAction>,
) -> laravel::Result<StatusCode> {
    let branch_id = tenancy.here_any(&[
        Permission::InventoryAdjust,
        Permission::InventoryApprove,
        Permission::PrescriptionsVerify,
    ])?;
    let tenant_id = tenancy.tenant_id;

    db::transaction(async |_| {
        lock(tenant_id, id).await?;
        let now = laravel::now();
        db::query!(
            "INSERT INTO recall_actions (tenant_id, recall_id, branch_id, note, created_by, created_at)
             VALUES ({tenant_id}, {id}, {branch_id}, {input.note}, {tenancy.user_id}, {now})"
        )
        .insert()
        .await?;
        audit::record(tenancy.event("recall.action").branch(branch_id).target("recall", id)).await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// The batch of an open recall, which it locks.
async fn lock(tenant_id: i64, id: i64) -> laravel::Result<i64> {
    let (batch_id, status) =
        db::query!("SELECT batch_id, status FROM recalls WHERE tenant_id = {tenant_id} AND id = {id} FOR UPDATE")
            .select_one_as::<(i64, RecallStatus)>()
            .await?
            .or_abort(404)?;
    if status != RecallStatus::Open {
        laravel::abort!(409, "This recall is closed.");
    }

    Ok(batch_id)
}

#[laravel::input]
#[validate(authenticated)]
pub struct Closing {
    /// The recall was a mistake. The batch stays blocked until someone releases it.
    withdraw: bool,
    #[validate(required, max_length(500))]
    outcome: String,
}

/// Ends a recall: when no pack is left in any branch, or because it was a mistake.
pub async fn close(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Closing>,
) -> laravel::Result<StatusCode> {
    tenancy.here(Permission::InventoryApprove)?;
    let tenant_id = tenancy.tenant_id;

    db::transaction(async |_| {
        let batch_id = db::query!("SELECT batch_id FROM recalls WHERE tenant_id = {tenant_id} AND id = {id}")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        lock_batches(tenant_id, &[batch_id]).await?;
        lock(tenant_id, id).await?;
        let (status, in_force_for) = if input.withdraw {
            let blocked = BatchStatus::Blocked;
            db::query!(
                "UPDATE medicine_batches SET status = {blocked} WHERE tenant_id = {tenant_id} AND id = {batch_id}"
            )
            .update()
            .await?;
            (RecallStatus::Withdrawn, None)
        } else {
            let held = db::query!(
                "SELECT CAST(COALESCE(SUM(quantity), 0) AS SIGNED) FROM stock_balances
                 WHERE tenant_id = {tenant_id} AND batch_id = {batch_id}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            if held + in_transit(tenant_id, batch_id).await? > 0 {
                laravel::abort!(
                    409,
                    "Some of this batch is still in stock. Return or destroy it in every branch first."
                );
            }
            (RecallStatus::Completed, Some(batch_id))
        };
        let now = laravel::now();
        db::query!(
            "UPDATE recalls SET status = {status}, in_force_for = {in_force_for}, outcome = {input.outcome},
                 closed_by = {tenancy.user_id}, closed_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event("recall.closed")
                .target("recall", id)
                .details(json!({ "status": status, "outcome": input.outcome })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
