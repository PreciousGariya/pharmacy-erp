use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::payments;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::contains;

pub const VIEWERS: &[Permission] = &[
    Permission::SalesCreate,
    Permission::SalesPost,
    Permission::SalesReturn,
    Permission::PaymentsRefund,
    Permission::PaymentsApprove,
];

#[laravel::query]
pub struct Filter {
    /// Part of the invoice number, or of the customer's name or phone number.
    search: Option<String>,
    /// Show sales before this ID.
    before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    number: String,
    sold_on: Date,
    customer_name: Option<String>,
    customer_phone: Option<String>,
    discount: Decimal,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
    returned: Decimal,
    sold_by: String,
    created_at: Timestamp,
}

pub async fn index(tenancy: Tenancy, Query(filter): Query<Filter>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(VIEWERS)?);
    let like = contains(filter.search.as_deref().unwrap_or(""));
    let before = filter.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT s.id, s.number, s.sold_on, s.customer_name, s.customer_phone, s.discount, s.taxable, s.tax, s.total,
             COALESCE((SELECT SUM(r.total) FROM sale_returns r WHERE r.sale_id = s.id), 0) AS returned,
             u.name AS sold_by, s.created_at
         FROM sales s
         JOIN users u ON u.id = s.sold_by
         WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.id < {before}
           AND (s.number LIKE {like} OR s.customer_name LIKE {like} OR s.customer_phone LIKE {like})
         ORDER BY s.id DESC LIMIT 51"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 50;
    rows.truncate(50);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({ "data": rows, "next_before": next })))
}

#[derive(Serialize, db::FromRow)]
struct ItemRow {
    id: i64,
    line: i32,
    medicine_id: i64,
    medicine_name: String,
    hsn_code: Option<String>,
    batch_no: String,
    expires_on: Date,
    base_unit: String,
    unit_name: String,
    unit_quantity: i64,
    quantity: i64,
    returned: i64,
    mrp: Decimal,
    price: Decimal,
    price_quantity: i64,
    discount_percent: Decimal,
    gst_rate: Decimal,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost: Option<Decimal>,
}

#[derive(Serialize, db::FromRow)]
struct ReturnRow {
    id: i64,
    number: String,
    reason: String,
    total: Decimal,
    refunded: Decimal,
    posted_by: String,
    created_at: Timestamp,
}

/// What a credit note says of one line of the sale.
#[derive(Serialize, db::FromRow)]
struct ReturnItemRow {
    #[serde(skip)]
    sale_return_id: i64,
    sale_item_id: i64,
    quantity: i64,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
}

/// A sale of the branch as its receipt shows it.
pub async fn find(tenancy: &Tenancy, branch_id: i64, id: i64) -> laravel::Result<Value> {
    let tenant_id = tenancy.tenant_id;
    let (seller, prescription, buyer, due_on) = db::query!(
        "SELECT s.seller, p.number, s.buyer, s.due_on FROM sales s LEFT JOIN prescriptions p ON p.id = s.prescription_id
         WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.id = {id}"
    )
    .select_one_as::<(Value, Option<String>, Option<Value>, Option<Date>)>()
    .await?
    .or_abort(404)?;
    let sale = db::query!(
        "SELECT s.id, s.number, s.sold_on, s.customer_name, s.customer_phone, s.discount, s.taxable, s.tax, s.total,
             COALESCE((SELECT SUM(r.total) FROM sale_returns r WHERE r.sale_id = s.id), 0) AS returned,
             u.name AS sold_by, s.created_at
         FROM sales s
         JOIN users u ON u.id = s.sold_by
         WHERE s.tenant_id = {tenant_id} AND s.id = {id}"
    )
    .select_one_as::<Row>()
    .await?
    .or_abort(404)?;
    let costs = tenancy.can_in(Permission::FinanceCostView, branch_id);
    let items = db::query!(
        "SELECT i.id, i.line, i.medicine_id, i.medicine_name, i.hsn_code, b.batch_no, b.expires_on, u.name AS base_unit,
             i.unit_name, i.unit_quantity, i.quantity, i.returned, i.mrp, i.price, i.price_quantity,
             i.discount_percent, i.gst_rate, i.taxable, i.tax, i.total, IF({costs}, i.cost, NULL) AS cost
         FROM sale_items i
         JOIN medicine_batches b ON b.id = i.batch_id
         JOIN medicine_units u ON u.medicine_id = i.medicine_id AND u.quantity = 1
         WHERE i.tenant_id = {tenant_id} AND i.sale_id = {id} ORDER BY i.id"
    )
    .select_as::<ItemRow>()
    .await?;
    let returns = db::query!(
        "SELECT r.id, r.number, r.reason, r.total,
             COALESCE((SELECT SUM(a.amount) FROM payment_allocations a WHERE a.sale_return_id = r.id), 0) AS refunded,
             u.name AS posted_by, r.created_at
         FROM sale_returns r JOIN users u ON u.id = r.posted_by
         WHERE r.tenant_id = {tenant_id} AND r.sale_id = {id} ORDER BY r.id"
    )
    .select_as::<ReturnRow>()
    .await?;
    let returned = db::query!(
        "SELECT i.sale_return_id, i.sale_item_id, i.quantity, i.taxable, i.tax, i.total
         FROM sale_return_items i JOIN sale_returns r ON r.id = i.sale_return_id
         WHERE r.tenant_id = {tenant_id} AND r.sale_id = {id} ORDER BY i.id"
    )
    .select_as::<ReturnItemRow>()
    .await?;
    let returns: Vec<_> = returns
        .iter()
        .map(|entry| {
            let mut value = json!(entry);
            let items = returned.iter().filter(|item| item.sale_return_id == entry.id);
            value["items"] = json!(items.collect::<Vec<_>>());
            value
        })
        .collect();
    let payments = payments::of_sale(tenant_id, id).await?;
    let mut open = &sale.total - &sale.returned;
    for payment in &payments {
        match payment.direction {
            payments::Direction::In => open -= &payment.amount,
            payments::Direction::Out => open += &payment.amount,
        }
    }

    let mut value = json!(sale);
    value["seller"] = seller;
    value["buyer"] = json!(buyer);
    value["due_on"] = json!(due_on);
    value["prescription_number"] = json!(prescription);
    value["items"] = json!(items);
    value["returns"] = json!(returns);
    value["payments"] = json!(payments);
    // What the customer still owes on it. Below zero, it is what may be refunded...
    value["open"] = json!(open);

    Ok(value)
}

pub async fn show(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let branch_id = tenancy.here_any(VIEWERS)?;

    Ok(Json(json!({ "data": find(&tenancy, branch_id, id).await? })))
}
