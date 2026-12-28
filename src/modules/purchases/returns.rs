use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::accounting::{self, Account, Entry, Party, credit, debit};
use crate::modules::audit;
use crate::modules::inventory::{Bucket, MovementKind, Place, Source, issue, lock_batches};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::{money, sequences};

#[laravel::input]
#[derive(Serialize)]
pub struct LineInput {
    goods_receipt_item_id: i64,
    location_id: i64,
    bucket: Bucket,
    /// Base units.
    #[validate(min_value(1), max_value(1_000_000_000))]
    quantity: i64,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewReturn {
    goods_receipt_id: i64,
    #[validate(required, max_length(500))]
    reason: String,
    #[validate(min_items(1), max_items(500))]
    lines: Vec<LineInput>,
}

#[derive(db::FromRow)]
struct Item {
    id: i64,
    batch_id: i64,
    arrived: i64,
    returned: i64,
    taxable: Decimal,
    gst_rate: Decimal,
}

/// Sends goods of one receipt back. The credit is their share of what the receipt charged.
pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewReturn>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PurchaseApprove)?);
    let receipt_id = input.goods_receipt_id;

    let id = once(&tenancy, "purchase_return", &key, &input, async {
        let batch_ids = db::query!(
            "SELECT DISTINCT batch_id FROM goods_receipt_items
             WHERE tenant_id = {tenant_id} AND goods_receipt_id = {receipt_id}"
        )
        .select_as::<i64>()
        .await?;
        lock_batches(tenant_id, &batch_ids).await?;
        let supplier_id = db::query!(
            "SELECT supplier_id FROM goods_receipts
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {receipt_id} AND status = 'posted'
             FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
        let mut items = db::query!(
            "SELECT id, batch_id, (quantity + free_quantity) * unit_quantity AS arrived, returned, taxable, gst_rate
             FROM goods_receipt_items WHERE tenant_id = {tenant_id} AND goods_receipt_id = {receipt_id} FOR UPDATE"
        )
        .select_as::<Item>()
        .await?;

        let number = sequences::next(tenant_id, branch_id, "PR", tenancy.today()?).await?;
        let (now, zero) = (laravel::now(), money::zero());
        let id = db::query!(
            "INSERT INTO purchase_returns (tenant_id, branch_id, supplier_id, goods_receipt_id, number, reason, taxable,
                 tax, total, posted_by, created_at)
             VALUES ({tenant_id}, {branch_id}, {supplier_id}, {receipt_id}, {number}, {input.reason}, {zero}, {zero},
                 {zero}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;

        let (mut total_taxable, mut total_tax, mut total_cost) = (money::zero(), money::zero(), money::zero());
        for line in &input.lines {
            let Some(item) = items.iter_mut().find(|item| item.id == line.goods_receipt_item_id) else {
                invalid!(lines => "Choose lines of this receipt.")
            };
            if item.returned + line.quantity > item.arrived {
                laravel::abort!(409, "This is more than the receipt still has to return.");
            }
            let taxable = money::share(&item.taxable, item.arrived, item.returned, line.quantity);
            let tax = money::tax_on(&taxable, &item.gst_rate);

            let line_id = db::query!(
                "INSERT INTO purchase_return_items (tenant_id, purchase_return_id, goods_receipt_item_id, quantity,
                     taxable, tax, cost)
                 VALUES ({tenant_id}, {id}, {item.id}, {line.quantity}, {taxable}, {tax}, 0)"
            )
            .insert_returning_id()
            .await?
            .or_abort(500)?;
            let source = Source {
                tenant_id,
                actor_user_id: tenancy.user_id,
                kind: MovementKind::PurchaseReturn,
                reference_type: "purchase_return",
                reference_id: Some(id),
                line: line_id,
                reason: Some(&input.reason),
            };
            let place = Place {
                branch_id,
                location_id: line.location_id,
                batch_id: item.batch_id,
                bucket: line.bucket,
            };
            let mut cost = money::zero();
            for issued in issue(&source, place, line.quantity).await? {
                cost += &issued.unit_cost * &Decimal::from(issued.quantity);
            }
            let cost = cost.round(2);
            db::query!("UPDATE purchase_return_items SET cost = {cost} WHERE id = {line_id}")
                .update()
                .await?;
            db::query!("UPDATE goods_receipt_items SET returned = returned + {line.quantity} WHERE id = {item.id}")
                .update()
                .await?;
            item.returned += line.quantity;
            total_cost += cost;
            total_taxable += taxable;
            total_tax += tax;
        }

        let total = &total_taxable + &total_tax;
        db::query!(
            "UPDATE purchase_returns SET taxable = {total_taxable}, tax = {total_tax}, total = {total} WHERE id = {id}"
        )
        .update()
        .await?;
        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: tenancy.today()?,
            reference_type: "purchase_return",
            reference_id: Some(id),
            narration: &format!("Return to supplier {number}"),
        };
        accounting::post(
            entry,
            &[
                debit(Account::Payable, &total).of(Some(Party::Supplier(supplier_id))),
                credit(Account::GstInput, &total_tax),
                credit(Account::Stock, &total_cost),
                // The stock may have cost something else than this receipt charged...
                credit(Account::PurchaseDifferences, &(&total_taxable - &total_cost)),
            ],
        )
        .await?;
        audit::record(
            tenancy
                .event("purchase_return.posted")
                .branch(branch_id)
                .target("purchase_return", id)
                .details(json!({ "number": number, "total": total, "return": input })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    number: String,
    supplier: String,
    receipt_number: String,
    reason: String,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
    created_at: Timestamp,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<super::invoices::Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (
        tenancy.tenant_id,
        tenancy.here_any(&[Permission::PurchaseCreate, Permission::FinanceCostView])?,
    );
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT p.id, p.number, s.name AS supplier, r.number AS receipt_number, p.reason, p.taxable, p.tax, p.total,
             p.created_at
         FROM purchase_returns p
         JOIN suppliers s ON s.id = p.supplier_id
         JOIN goods_receipts r ON r.id = p.goods_receipt_id
         WHERE p.tenant_id = {tenant_id} AND p.branch_id = {branch_id} AND p.id < {before}
         ORDER BY p.id DESC LIMIT 51"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 50;
    rows.truncate(50);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({ "data": rows, "next_before": next })))
}
