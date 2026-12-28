//! Stock that nobody may use or that soon expires, with where it came from. Sales skip expired stock by its date;
//! getting rid of it is a return to the supplier or a disposal (`inventory::adjustments`).
use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::batches::{BatchStatus, days_after};
use crate::modules::inventory::Bucket;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

const PER_PAGE: i64 = 100;

#[laravel::query]
pub struct Window {
    /// How many days ahead to look.
    within: Option<i32>,
    offset: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Row {
    batch_id: i64,
    medicine: String,
    base_unit: String,
    batch_no: String,
    expires_on: Date,
    batch_status: BatchStatus,
    location_id: i64,
    location: String,
    bucket: Bucket,
    quantity: i64,
    /// The last supplier of the batch in this branch, for a return.
    supplier: Option<String>,
    receipt_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<Decimal>,
}

pub async fn index(tenancy: Tenancy, Query(window): Query<Window>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::InventoryView)?);
    let today = tenancy.today()?;
    let until = days_after(today, window.within.unwrap_or(90).clamp(0, 3650))?;
    let costs = tenancy.can_in(Permission::FinanceCostView, branch_id);
    let (offset, limit) = (window.offset.unwrap_or(0).max(0), PER_PAGE + 1);
    let mut rows = db::query!(
        "SELECT s.batch_id, m.name AS medicine, u.name AS base_unit, b.batch_no, b.expires_on, b.status AS batch_status,
             s.location_id, l.code AS location, s.bucket, s.quantity, p.name AS supplier, g.number AS receipt_number,
             IF({costs}, ROUND(s.quantity * (
                 SELECT SUM(c.remaining * c.unit_cost) / SUM(c.remaining) FROM cost_layers c
                 WHERE c.tenant_id = s.tenant_id AND c.branch_id = s.branch_id AND c.batch_id = s.batch_id
                   AND c.remaining > 0
             ), 2), NULL) AS value
         FROM stock_balances s
         JOIN medicine_batches b ON b.id = s.batch_id
         JOIN medicines m ON m.id = b.medicine_id
         JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
         JOIN locations l ON l.id = s.location_id
         LEFT JOIN goods_receipts g ON g.id = (
             SELECT MAX(x.id) FROM goods_receipts x
             JOIN goods_receipt_items i ON i.goods_receipt_id = x.id
             WHERE x.tenant_id = s.tenant_id AND x.branch_id = s.branch_id AND i.batch_id = s.batch_id
               AND x.status = 'posted'
         )
         LEFT JOIN suppliers p ON p.id = g.supplier_id
         WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.quantity > 0
           AND (b.expires_on <= {until} OR b.status = 'recalled' OR s.bucket = 'damaged')
         ORDER BY b.expires_on, s.id LIMIT {limit} OFFSET {offset}"
    )
    .select_as::<Row>()
    .await?;
    let next = (rows.len() as i64 == limit).then_some(offset + PER_PAGE);
    rows.truncate(PER_PAGE as usize);

    Ok(Json(json!({ "data": rows, "next_offset": next, "today": today })))
}
