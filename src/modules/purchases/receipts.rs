use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{gst_rate, lookup, orders, pack, sees_prices};
use crate::modules::accounting::{self, Account, Entry, credit, debit};
use crate::modules::batches::{self, BatchInput};
use crate::modules::inventory::{Bucket, MovementKind, Place, Source, lock_medicines, receive};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, suppliers, warehouse};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::{money, sequences};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    /// Written down, but not in stock.
    Draft,
    Posted,
    Cancelled,
}

#[laravel::input]
#[derive(Serialize)]
pub struct LineInput {
    /// The order line these goods are for. It gives the medicine, pack, price and tax.
    purchase_order_item_id: Option<i64>,
    medicine_id: Option<i64>,
    unit_id: Option<i64>,
    unit_price: Option<Decimal>,
    discount_percent: Option<Decimal>,
    gst_rate: Option<Decimal>,
    /// Packs to pay for.
    #[validate(min_value(0), max_value(1_000_000))]
    quantity: i64,
    /// Packs that came free, such as the 1 of a 10+1 scheme.
    #[validate(min_value(0), max_value(1_000_000))]
    free_quantity: i64,
    batch: BatchInput,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewReceipt {
    supplier_id: i64,
    purchase_order_id: Option<i64>,
    location_id: i64,
    #[validate(max_length(100))]
    delivery_note: Option<String>,
    #[validate(min_items(1), max_items(500))]
    lines: Vec<LineInput>,
}

struct Priced {
    medicine_id: i64,
    unit_name: String,
    unit_quantity: i64,
    unit_price: Decimal,
    discount_percent: Decimal,
    gst_rate: Decimal,
}

/// Writes a receipt down. Stock arrives when it's posted.
pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewReceipt>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PurchasePost)?);

    let id = once(&tenancy, "goods_receipt", &key, &input, async {
        suppliers::active(tenant_id, input.supplier_id).await?;
        warehouse::active(tenant_id, branch_id, input.location_id).await?;
        let order = match input.purchase_order_id {
            Some(id) => orders::open_lines(tenant_id, branch_id, input.supplier_id, id).await?,
            None => Vec::new(),
        };
        let ids: Vec<_> = input.lines.iter().filter_map(|line| line.medicine_id).collect();
        let (medicines, units) = lookup(tenant_id, &ids).await?;

        let mut lines = Vec::new();
        for line in &input.lines {
            let priced = match line.purchase_order_item_id {
                Some(item_id) => {
                    let Some(ordered) = order.iter().find(|item| item.id == item_id) else {
                        invalid!(lines => "Choose lines of the chosen order.")
                    };
                    if ordered.received + line.quantity * ordered.unit_quantity
                        > ordered.quantity * ordered.unit_quantity
                    {
                        invalid!(lines => "This is more than was ordered. Receive the rest without the order.");
                    }
                    Priced {
                        medicine_id: ordered.medicine_id,
                        unit_name: ordered.unit_name.clone(),
                        unit_quantity: ordered.unit_quantity,
                        unit_price: line.unit_price.clone().unwrap_or_else(|| ordered.unit_price.clone()),
                        discount_percent: line
                            .discount_percent
                            .clone()
                            .unwrap_or_else(|| ordered.discount_percent.clone()),
                        gst_rate: line.gst_rate.clone().unwrap_or_else(|| ordered.gst_rate.clone()),
                    }
                }
                None => {
                    let (medicine, unit) = pack(
                        &medicines,
                        &units,
                        line.medicine_id.unwrap_or(0),
                        line.unit_id.unwrap_or(0),
                    )?;
                    let Some(unit_price) = line.unit_price.clone() else {
                        invalid!(lines => "Enter the price of each line without an order.")
                    };
                    Priced {
                        medicine_id: medicine.id,
                        unit_name: unit.name.clone(),
                        unit_quantity: unit.quantity,
                        unit_price,
                        discount_percent: line.discount_percent.clone().unwrap_or_else(money::zero),
                        gst_rate: gst_rate(line.gst_rate.as_ref(), medicine)?,
                    }
                }
            };
            money::check(&priced.unit_price, 4)?;
            money::check_percent(&priced.discount_percent)?;
            money::check_percent(&priced.gst_rate)?;
            if line.quantity + line.free_quantity < 1 {
                invalid!(lines => "Enter how many packs arrived.");
            }
            lines.push((line, priced));
        }

        let medicine_ids: Vec<_> = lines.iter().map(|(_, priced)| priced.medicine_id).collect();
        lock_medicines(tenant_id, &medicine_ids).await?;
        let number = sequences::next(tenant_id, branch_id, "GRN", tenancy.today()?).await?;
        let (status, now, zero) = (ReceiptStatus::Draft, laravel::now(), money::zero());
        let id = db::query!(
            "INSERT INTO goods_receipts (tenant_id, branch_id, location_id, supplier_id, purchase_order_id, number,
                 status, delivery_note, taxable, tax, created_by, created_at, updated_at)
             VALUES ({tenant_id}, {branch_id}, {input.location_id}, {input.supplier_id}, {input.purchase_order_id},
                 {number}, {status}, {input.delivery_note}, {zero}, {zero}, {tenancy.user_id}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;

        let (mut total_taxable, mut total_tax) = (money::zero(), money::zero());
        for (line, priced) in &lines {
            let batch_id = batches::find_or_create(&tenancy, priced.medicine_id, &line.batch).await?;
            let gross = &priced.unit_price * &Decimal::from(line.quantity);
            let taxable = money::less_percent(&gross, &priced.discount_percent);
            let tax = money::tax_on(&taxable, &priced.gst_rate);
            // The buyer pays for 10 strips and stocks 11, so each tablet costs a little less...
            let arrived = (line.quantity + line.free_quantity) * priced.unit_quantity;
            let unit_cost = (&taxable / &Decimal::from(arrived)).round(6);
            db::query!(
                "INSERT INTO goods_receipt_items (tenant_id, goods_receipt_id, purchase_order_item_id, medicine_id,
                     unit_name, unit_quantity, quantity, free_quantity, batch_id, unit_price, discount_percent,
                     gst_rate, taxable, tax, unit_cost, returned)
                 VALUES ({tenant_id}, {id}, {line.purchase_order_item_id}, {priced.medicine_id}, {priced.unit_name},
                     {priced.unit_quantity}, {line.quantity}, {line.free_quantity}, {batch_id}, {priced.unit_price},
                     {priced.discount_percent}, {priced.gst_rate}, {taxable}, {tax}, {unit_cost}, 0)"
            )
            .insert()
            .await?;
            total_taxable += taxable;
            total_tax += tax;
        }
        db::query!("UPDATE goods_receipts SET taxable = {total_taxable}, tax = {total_tax} WHERE id = {id}")
            .update()
            .await?;
        audit::record(
            tenancy
                .event("goods_receipt.drafted")
                .branch(branch_id)
                .target("goods_receipt", id)
                .details(json!({ "number": number, "receipt": input })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[derive(db::FromRow)]
struct Draft {
    location_id: i64,
    purchase_order_id: Option<i64>,
    supplier_id: i64,
    status: ReceiptStatus,
    number: String,
    taxable: Decimal,
}

#[derive(db::FromRow)]
struct Item {
    id: i64,
    purchase_order_item_id: Option<i64>,
    medicine_id: i64,
    unit_quantity: i64,
    quantity: i64,
    free_quantity: i64,
    batch_id: i64,
    unit_cost: Decimal,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    /// Puts the goods in stock, or cancels the draft.
    post: bool,
}

pub async fn decide(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Decision>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PurchasePost)?);

    db::transaction(async |_| {
        let items = db::query!(
            "SELECT id, purchase_order_item_id, medicine_id, unit_quantity, quantity, free_quantity, batch_id, unit_cost
             FROM goods_receipt_items WHERE tenant_id = {tenant_id} AND goods_receipt_id = {id} ORDER BY id"
        )
        .select_as::<Item>()
        .await?;
        let medicine_ids: Vec<_> = items.iter().map(|item| item.medicine_id).collect();
        lock_medicines(tenant_id, &medicine_ids).await?;
        let receipt = db::query!(
            "SELECT location_id, purchase_order_id, supplier_id, status, number, taxable FROM goods_receipts
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
        )
        .select_one_as::<Draft>()
        .await?
        .or_abort(404)?;
        if receipt.status != ReceiptStatus::Draft {
            laravel::abort!(409, "This receipt was already posted or cancelled.");
        }

        if input.post {
            for item in &items {
                let source = Source {
                    tenant_id,
                    actor_user_id: tenancy.user_id,
                    kind: MovementKind::Purchase,
                    reference_type: "goods_receipt",
                    reference_id: Some(id),
                    line: item.id,
                    reason: None,
                };
                let place = Place {
                    branch_id,
                    location_id: receipt.location_id,
                    batch_id: item.batch_id,
                    bucket: Bucket::Saleable,
                };
                let arrived = (item.quantity + item.free_quantity) * item.unit_quantity;
                receive(&source, place, arrived, &item.unit_cost).await?;
            }
            let entry = Entry {
                tenant_id,
                branch_id,
                posted_by: Some(tenancy.user_id),
                date: tenancy.today()?,
                reference_type: "goods_receipt",
                reference_id: Some(id),
                narration: &format!("Goods received, {}", receipt.number),
            };
            accounting::post(
                entry,
                &[
                    debit(Account::Stock, &receipt.taxable),
                    credit(Account::GoodsNotInvoiced, &receipt.taxable),
                ],
            )
            .await?;
            if let Some(order_id) = receipt.purchase_order_id {
                orders::open_lines(tenant_id, branch_id, receipt.supplier_id, order_id).await?;
                let received: Vec<_> = items
                    .iter()
                    .filter_map(|item| Some((item.purchase_order_item_id?, item.quantity * item.unit_quantity)))
                    .filter(|(_, quantity)| *quantity > 0)
                    .collect();
                orders::add_received(tenant_id, order_id, &received).await?;
            }
        }

        let status = if input.post {
            ReceiptStatus::Posted
        } else {
            ReceiptStatus::Cancelled
        };
        let now = laravel::now();
        db::query!(
            "UPDATE goods_receipts
             SET status = {status}, posted_by = {tenancy.user_id}, posted_at = {now}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event(if input.post {
                    "goods_receipt.posted"
                } else {
                    "goods_receipt.cancelled"
                })
                .branch(branch_id)
                .target("goods_receipt", id),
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
    status: ReceiptStatus,
    supplier_id: i64,
    supplier: String,
    order_number: Option<String>,
    purchase_invoice_id: Option<i64>,
    delivery_note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    taxable: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tax: Option<Decimal>,
    created_at: Timestamp,
}

#[derive(Serialize, db::FromRow)]
struct LineRow {
    id: i64,
    #[serde(skip)]
    goods_receipt_id: i64,
    medicine: String,
    base_unit: String,
    batch_no: String,
    unit_name: String,
    unit_quantity: i64,
    quantity: i64,
    free_quantity: i64,
    returned: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit_price: Option<Decimal>,
}

#[laravel::query]
pub struct Filter {
    supplier_id: Option<i64>,
    /// Only posted receipts that no supplier invoice covers yet.
    #[default]
    uninvoiced: bool,
    before: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(filter): Query<Filter>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(suppliers::handlers::VIEWERS)?);
    let (before, prices) = (filter.before.unwrap_or(i64::MAX), sees_prices(&tenancy));
    let mut rows = db::query!(
        "SELECT r.id, r.number, r.status, r.supplier_id, s.name AS supplier, o.number AS order_number,
             r.purchase_invoice_id, r.delivery_note, IF({prices}, r.taxable, NULL) AS taxable,
             IF({prices}, r.tax, NULL) AS tax, r.created_at
         FROM goods_receipts r
         JOIN suppliers s ON s.id = r.supplier_id
         LEFT JOIN purchase_orders o ON o.id = r.purchase_order_id
         WHERE r.tenant_id = {tenant_id} AND r.branch_id = {branch_id} AND r.id < {before}
           AND ({filter.supplier_id} IS NULL OR r.supplier_id = {filter.supplier_id})
           AND (NOT {filter.uninvoiced} OR (r.status = 'posted' AND r.purchase_invoice_id IS NULL))
         ORDER BY r.id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let lines = if ids.is_empty() {
        Vec::new()
    } else {
        db::query!(
            "SELECT i.id, i.goods_receipt_id, m.name AS medicine, u.name AS base_unit, b.batch_no, i.unit_name,
                 i.unit_quantity, i.quantity, i.free_quantity, i.returned, IF({prices}, i.unit_price, NULL) AS unit_price
             FROM goods_receipt_items i
             JOIN medicines m ON m.id = i.medicine_id
             JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
             JOIN medicine_batches b ON b.id = i.batch_id
             WHERE i.tenant_id = {tenant_id} AND i.goods_receipt_id IN ({...ids}) ORDER BY i.id"
        )
        .select_as::<LineRow>()
        .await?
    };
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["lines"] = json!(
                lines
                    .iter()
                    .filter(|line| line.goods_receipt_id == row.id)
                    .collect::<Vec<_>>()
            );
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}
