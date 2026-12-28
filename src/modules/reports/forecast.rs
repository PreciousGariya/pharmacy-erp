//! How much to order, from an average. Design and limits: docs/adr/009-assistant-and-forecasts.md
use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;

use super::Scope;
use super::queries::{LIMIT, values};

/// Days of use to look back on.
const LOOK_BACK: i64 = 90;
/// A medicine that is newer than this counts as this old, so that one busy day doesn't fill the shelf.
const LEAST_DAYS: i64 = 28;
const RECENT: i64 = 30;
/// The stock to order for: 30 days, and 7 for the delivery.
const COVER: i64 = 37;

/// The use to expect in `days`, rounded up. `known` is how long the medicine has been in the branch.
fn expected(used: i64, known: i64, days: i64) -> i64 {
    let over = known.clamp(LEAST_DAYS, LOOK_BACK);

    (used.max(0) * days + over - 1) / over
}

fn suggested(used: i64, known: i64, reorder_level: i64, available: i64, on_order: i64) -> i64 {
    (expected(used, known, COVER).max(reorder_level) - available - on_order).max(0)
}

#[derive(db::FromRow)]
struct Use {
    branch: String,
    medicine: String,
    unit: String,
    reorder_level: i64,
    available: i64,
    on_order: i64,
    /// Whole days since its first stock.
    known: i64,
    used: i64,
    recent: i64,
    before: i64,
}

#[derive(Serialize)]
struct Row {
    branch: String,
    medicine: String,
    unit: String,
    suggested: i64,
    available: i64,
    on_order: i64,
    days_left: Option<i64>,
    used: i64,
    /// Nothing to compare for a medicine that was new then.
    expected: Option<i64>,
    actual: i64,
}

pub async fn rows(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        today,
        ..
    } = scope;
    let now = laravel::now();
    let recent = now.minus(RECENT.days()).timestamp();
    let start = now.minus(LOOK_BACK.days()).timestamp();
    let earlier = now.minus((LOOK_BACK + RECENT).days()).timestamp();
    let now = now.timestamp();

    let used = db::query!(
        "SELECT w.name AS branch, m.name AS medicine, n.name AS unit, COALESCE(m.reorder_level, 0) AS reorder_level,
             COALESCE(s.quantity, 0) AS available, COALESCE(o.quantity, 0) AS on_order,
             COALESCE(TIMESTAMPDIFF(DAY, f.first_at, {now}), 0) AS known,
             COALESCE(u.used, 0) AS used, COALESCE(u.recent, 0) AS recent, COALESCE(u.earlier, 0) AS `before`
         FROM medicines m
         JOIN branches w ON w.tenant_id = m.tenant_id AND w.id IN ({...branches})
         JOIN medicine_units n ON n.medicine_id = m.id AND n.quantity = 1
         LEFT JOIN (
             SELECT v.branch_id, b.medicine_id,
                 CAST(-SUM(IF(v.created_at > {start}, v.quantity, 0)) AS SIGNED) AS used,
                 CAST(-SUM(IF(v.created_at > {recent}, v.quantity, 0)) AS SIGNED) AS recent,
                 CAST(-SUM(IF(v.created_at <= {recent}, v.quantity, 0)) AS SIGNED) AS earlier
             FROM stock_movements v JOIN medicine_batches b ON b.id = v.batch_id
             WHERE v.tenant_id = {tenant_id} AND v.branch_id IN ({...branches}) AND v.created_at > {earlier}
               AND v.kind IN ('sale', 'sale_return', 'ward_issue', 'ward_return')
             GROUP BY v.branch_id, b.medicine_id
         ) u ON u.branch_id = w.id AND u.medicine_id = m.id
         LEFT JOIN (
             SELECT s.branch_id, b.medicine_id, CAST(SUM(s.quantity) AS SIGNED) AS quantity
             FROM stock_balances s JOIN medicine_batches b ON b.id = s.batch_id
             WHERE s.tenant_id = {tenant_id} AND s.branch_id IN ({...branches}) AND s.bucket = 'saleable'
               AND b.status = 'active' AND b.expires_on >= {today}
             GROUP BY s.branch_id, b.medicine_id
         ) s ON s.branch_id = w.id AND s.medicine_id = m.id
         LEFT JOIN (
             SELECT p.branch_id, i.medicine_id,
                 CAST(SUM(GREATEST(i.quantity * i.unit_quantity - i.received, 0)) AS SIGNED) AS quantity
             FROM purchase_order_items i JOIN purchase_orders p ON p.id = i.purchase_order_id
             WHERE p.tenant_id = {tenant_id} AND p.branch_id IN ({...branches}) AND p.status = 'approved'
             GROUP BY p.branch_id, i.medicine_id
         ) o ON o.branch_id = w.id AND o.medicine_id = m.id
         LEFT JOIN (
             SELECT c.branch_id, b.medicine_id, MIN(c.created_at) AS first_at
             FROM cost_layers c JOIN medicine_batches b ON b.id = c.batch_id
             WHERE c.tenant_id = {tenant_id} AND c.branch_id IN ({...branches})
             GROUP BY c.branch_id, b.medicine_id
         ) f ON f.branch_id = w.id AND f.medicine_id = m.id
         WHERE m.tenant_id = {tenant_id} AND m.status = 'active'
           AND (u.used > 0 OR COALESCE(s.quantity, 0) + COALESCE(o.quantity, 0) < m.reorder_level)
         ORDER BY w.name, m.name, m.id LIMIT {LIMIT}"
    )
    .select_as::<Use>()
    .await?;

    let mut rows: Vec<_> = used
        .into_iter()
        .map(|row| Row {
            suggested: suggested(row.used, row.known, row.reorder_level, row.available, row.on_order),
            days_left: (row.used > 0).then(|| row.available * row.known.clamp(LEAST_DAYS, LOOK_BACK) / row.used),
            expected: (row.known >= RECENT + LEAST_DAYS).then(|| expected(row.before, row.known - RECENT, RECENT)),
            branch: row.branch,
            medicine: row.medicine,
            unit: row.unit,
            available: row.available,
            on_order: row.on_order,
            used: row.used,
            actual: row.recent,
        })
        .collect();
    // What runs out first comes first...
    rows.sort_by_key(|row| (row.suggested == 0, row.days_left.unwrap_or(i64::MAX)));

    values(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_orders_for_the_average_and_never_less_than_the_reorder_level() {
        // 10 a day for 90 days...
        assert_eq!(expected(900, 400, 30), 300);
        assert_eq!(suggested(900, 400, 0, 100, 50), 220);
        assert_eq!(suggested(900, 400, 1000, 100, 50), 850);
        assert_eq!(suggested(900, 400, 0, 400, 0), 0);
        // One sale of 28 on the first day is one a day, not 28 a day...
        assert_eq!(expected(28, 0, 30), 30);
        // More came back than went out...
        assert_eq!(expected(-5, 400, 30), 0);
        assert_eq!(expected(1, 400, 30), 1);
    }

    /// How far the forecast of 30 days is off, in percent of what was used, on average over 200 made-up medicines.
    fn error(use_on: impl Fn(i64, i64) -> i64) -> i64 {
        let mut state = 7_u64;
        let mut random = |below: i64| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (state >> 33) as i64 % below
        };
        let mut off = 0;
        for _ in 0..200 {
            let days: Vec<_> = (0..120).map(|day| use_on(day, random(21))).collect();
            let actual: i64 = days[90..].iter().sum();
            off += (expected(days[..90].iter().sum(), 90, 30) - actual).abs() * 100 / actual.max(1);
        }

        off / 200
    }

    #[test]
    fn it_is_close_for_steady_use_and_late_for_rising_use() {
        let steady = error(|_, random| random);
        let rising = error(|day, random| random * (100 + day) / 100);
        println!("off by {steady}% for steady use, {rising}% for use that doubles in 100 days");
        assert!(steady <= 12, "{steady}");
        // The known weakness, which ADR-009 describes. Not a goal...
        assert!(rising > steady, "{rising}");
    }
}
