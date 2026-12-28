//! What needs attention in the branch, shown on the home page. Nothing is sent by SMS, WhatsApp or email.
use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::batches::days_after;
use crate::modules::compliance;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

/// How far ahead the alerts look, in days.
const EXPIRY_DAYS: i32 = 90;
const PAPER_DAYS: i32 = 60;

/// Counts for the user's own permissions. An alert without anything to do is left out.
pub async fn alerts(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let Some(branch_id) = tenancy.branch() else {
        return Ok(Json(json!({ "data": [] })));
    };
    let (tenant_id, today) = (tenancy.tenant_id, tenancy.today()?);
    let mut counts = Vec::new();

    if tenancy.can_in(Permission::InventoryView, branch_id) {
        let until = days_after(today, EXPIRY_DAYS)?;
        let (expired, expiring, recalled) = db::query!(
            "SELECT COUNT(DISTINCT IF(b.expires_on < {today}, b.id, NULL)),
                 COUNT(DISTINCT IF(b.expires_on BETWEEN {today} AND {until}, b.id, NULL)),
                 COUNT(DISTINCT IF(b.status = 'recalled', b.id, NULL))
             FROM stock_balances s JOIN medicine_batches b ON b.id = s.batch_id
             WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.quantity > 0"
        )
        .select_one_as::<(i64, i64, i64)>()
        .await?
        .or_abort(500)?;
        counts.extend([
            ("recalled", recalled),
            ("expired", expired),
            ("expiring", expiring),
            ("low_stock", low(tenant_id, branch_id, &tenancy).await?.len() as i64),
        ]);
    }
    if tenancy.can_in(Permission::PrescriptionsVerify, branch_id) {
        let waiting = db::query!(
            "SELECT COUNT(*) FROM prescriptions
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND status = 'recorded'"
        )
        .scalar::<i64>()
        .await?;
        counts.push(("prescriptions_waiting", waiting.unwrap_or(0)));
    }
    if tenancy.can_in(Permission::SalesPost, branch_id) {
        let now = laravel::now();
        let waiting = db::query!(
            "SELECT COUNT(*) FROM online_orders
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND status = 'placed' AND expires_at > {now}"
        )
        .scalar::<i64>()
        .await?;
        counts.push(("online_orders_waiting", waiting.unwrap_or(0)));
    }
    if compliance::handlers::VIEWERS
        .iter()
        .any(|&permission| tenancy.can_in(permission, branch_id))
    {
        let until = days_after(today, PAPER_DAYS)?;
        // Neither counts when a later one covers it...
        let licences = db::query!(
            "SELECT COUNT(*) FROM licences l
             WHERE l.tenant_id = {tenant_id} AND l.branch_id = {branch_id} AND l.withdrawn_at IS NULL
               AND l.valid_until <= {until}
               AND NOT EXISTS (SELECT 1 FROM licences n WHERE n.branch_id = l.branch_id AND n.kind = l.kind
                   AND n.withdrawn_at IS NULL AND (n.valid_until IS NULL OR n.valid_until > {until}))"
        )
        .scalar::<i64>()
        .await?;
        let reviews = db::query!(
            "SELECT COUNT(*) FROM compliance_signoffs s
             WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.withdrawn_at IS NULL
               AND s.review_on <= {until}
               AND NOT EXISTS (SELECT 1 FROM compliance_signoffs n WHERE n.branch_id = s.branch_id AND n.area = s.area
                   AND n.withdrawn_at IS NULL AND n.review_on > {until})"
        )
        .scalar::<i64>()
        .await?;
        counts.extend([
            ("licences_ending", licences.unwrap_or(0)),
            ("reviews_due", reviews.unwrap_or(0)),
        ]);
    }

    let data: Vec<_> = counts
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(kind, count)| json!({ "kind": kind, "count": count }))
        .collect();

    Ok(Json(json!({ "data": data })))
}

#[derive(Serialize, db::FromRow)]
struct Low {
    medicine_id: i64,
    medicine: String,
    base_unit: String,
    reorder_level: i64,
    /// What can be sold: no expired, blocked or recalled stock.
    saleable: i64,
    /// Ordered and not yet received, in base units.
    on_order: i64,
}

async fn low(tenant_id: i64, branch_id: i64, tenancy: &Tenancy) -> laravel::Result<Vec<Low>> {
    let today = tenancy.today()?;
    db::query!(
        "SELECT * FROM (
             SELECT m.id AS medicine_id, m.name AS medicine, u.name AS base_unit, m.reorder_level,
                 CAST(COALESCE((SELECT SUM(s.quantity) FROM stock_balances s
                     JOIN medicine_batches b ON b.id = s.batch_id
                     WHERE s.tenant_id = m.tenant_id AND s.branch_id = {branch_id} AND b.medicine_id = m.id
                       AND s.bucket = 'saleable' AND b.status = 'active' AND b.expires_on >= {today}), 0) AS SIGNED)
                     AS saleable,
                 CAST(COALESCE((SELECT SUM(GREATEST(i.quantity * i.unit_quantity - i.received, 0))
                     FROM purchase_order_items i JOIN purchase_orders o ON o.id = i.purchase_order_id
                     WHERE o.tenant_id = m.tenant_id AND o.branch_id = {branch_id} AND i.medicine_id = m.id
                       AND o.status = 'approved'), 0) AS SIGNED) AS on_order
             FROM medicines m
             JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
             WHERE m.tenant_id = {tenant_id} AND m.status = 'active' AND m.reorder_level > 0
         ) AS levels WHERE saleable < reorder_level ORDER BY saleable / reorder_level, medicine LIMIT 200"
    )
    .select_as::<Low>()
    .await
}

/// Medicines below their reorder level, the emptiest first, at most 200.
pub async fn low_stock(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let branch_id = tenancy.here(Permission::InventoryView)?;

    Ok(Json(
        json!({ "data": low(tenancy.tenant_id, branch_id, &tenancy).await? }),
    ))
}
