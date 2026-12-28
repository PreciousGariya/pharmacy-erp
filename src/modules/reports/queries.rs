use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::Value;

use super::{MOST_ROWS, Report, Scope};
use crate::modules::accounting::{Account, AccountKind};
use crate::modules::compliance::handlers::{RegisterPart, register_rows};
use crate::modules::inventory::adjustments::{AdjustmentKind, AdjustmentStatus};
use crate::modules::payments::{Direction, Mode};

/// One more than fits, so that the caller sees that there are too many.
pub(super) const LIMIT: i64 = MOST_ROWS as i64 + 1;

pub(super) fn values<T: Serialize>(rows: Vec<T>) -> laravel::Result<Vec<Value>> {
    Ok(rows.iter().map(serde_json::to_value).collect::<Result<_, _>>()?)
}

impl Report {
    /// The rows, at most [`MOST_ROWS`] and one. What the scope may not see is left out.
    pub async fn rows(self, scope: &Scope) -> laravel::Result<Vec<Value>> {
        let mut rows = match self {
            Self::SalesByDay => sales_by_day(scope).await,
            Self::SalesByMedicine => sales_by_medicine(scope).await,
            Self::SalesDocuments => sales_documents(scope).await,
            Self::GstOnSales => gst_on_sales(scope).await,
            Self::GstOnPurchases => gst_on_purchases(scope).await,
            Self::Purchases => purchases(scope).await,
            Self::StockValue => stock_value(scope, None).await,
            Self::ExpiringStock => stock_value(scope, Some(scope.to)).await,
            Self::ReorderForecast => super::forecast::rows(scope).await,
            Self::StockDifferences => stock_differences(scope).await,
            Self::PaymentsByMode => payments_by_mode(scope).await,
            Self::CustomerDues => customer_dues(scope).await,
            Self::SupplierDues => supplier_dues(scope).await,
            Self::WardConsumption => ward_consumption(scope).await,
            Self::ProfitAndLoss => profit_and_loss(scope).await,
            Self::ScheduledMedicines => scheduled_medicines(scope).await,
            Self::AuditTrail => audit_trail(scope).await,
        }?;
        if !scope.with_cost {
            for column in self.all_columns().iter().filter(|column| column.cost) {
                for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                    row.remove(column.key);
                }
            }
        }

        Ok(rows)
    }
}

#[derive(Serialize, db::FromRow)]
struct DayRow {
    day: Date,
    branch: String,
    invoices: i64,
    credit_notes: i64,
    discount: Decimal,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
}

async fn sales_by_day(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        from,
        to,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT d.day, b.name AS branch, CAST(SUM(d.invoices) AS SIGNED) AS invoices,
                 CAST(SUM(d.credit_notes) AS SIGNED) AS credit_notes, SUM(d.discount) AS discount,
                 SUM(d.taxable) AS taxable, SUM(d.tax) AS tax, SUM(d.total) AS total
             FROM (
                 SELECT sold_on AS day, branch_id, 1 AS invoices, 0 AS credit_notes, discount, taxable, tax, total
                 FROM sales
                 WHERE tenant_id = {tenant_id} AND branch_id IN ({...branches}) AND sold_on BETWEEN {from} AND {to}
                 UNION ALL
                 SELECT returned_on, branch_id, 0, 1, 0, -taxable, -tax, -total FROM sale_returns
                 WHERE tenant_id = {tenant_id} AND branch_id IN ({...branches}) AND returned_on BETWEEN {from} AND {to}
             ) d
             JOIN branches b ON b.id = d.branch_id
             GROUP BY d.day, b.id, b.name ORDER BY d.day, b.name LIMIT {LIMIT}"
        )
        .select_as::<DayRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct MedicineRow {
    medicine: String,
    quantity: i64,
    unit: String,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
    cost: Decimal,
    margin: Decimal,
    margin_percent: Option<Decimal>,
}

async fn sales_by_medicine(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        from,
        to,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT m.name AS medicine, l.quantity, u.name AS unit, l.taxable, l.tax, l.total, l.cost,
                 l.taxable - l.cost AS margin, ROUND(100 * (l.taxable - l.cost) / NULLIF(l.taxable, 0), 2) AS margin_percent
             FROM (
                 SELECT medicine_id, CAST(SUM(quantity) AS SIGNED) AS quantity, SUM(taxable) AS taxable,
                     SUM(tax) AS tax, SUM(total) AS total, SUM(cost) AS cost
                 FROM (
                     SELECT i.medicine_id, i.quantity, i.taxable, i.tax, i.total, i.cost
                     FROM sales s JOIN sale_items i ON i.tenant_id = s.tenant_id AND i.sale_id = s.id
                     WHERE s.tenant_id = {tenant_id} AND s.branch_id IN ({...branches})
                       AND s.sold_on BETWEEN {from} AND {to}
                     UNION ALL
                     SELECT i.medicine_id, -r.quantity, -r.taxable, -r.tax, -r.total, -r.cost
                     FROM sale_returns s
                     JOIN sale_return_items r ON r.tenant_id = s.tenant_id AND r.sale_return_id = s.id
                     JOIN sale_items i ON i.id = r.sale_item_id
                     WHERE s.tenant_id = {tenant_id} AND s.branch_id IN ({...branches})
                       AND s.returned_on BETWEEN {from} AND {to}
                 ) parts GROUP BY medicine_id
             ) l
             JOIN medicines m ON m.id = l.medicine_id
             JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
             ORDER BY l.total DESC, m.name, m.id LIMIT {LIMIT}"
        )
        .select_as::<MedicineRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct DocumentRow {
    sale_id: i64,
    day: Date,
    branch: String,
    document: String,
    number: String,
    gstin: Option<String>,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
}

async fn sales_documents(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        from,
        to,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT d.sale_id, d.day, b.name AS branch, d.document, d.number, NULLIF(d.gstin, 'null') AS gstin, d.taxable, d.tax, d.total
             FROM (
                 SELECT id AS sale_id, sold_on AS day, branch_id, 'invoice' AS document, number,
                     buyer->>'$.gstin' AS gstin, taxable, tax, total
                 FROM sales
                 WHERE tenant_id = {tenant_id} AND branch_id IN ({...branches}) AND sold_on BETWEEN {from} AND {to}
                 UNION ALL
                 SELECT s.id, r.returned_on, r.branch_id, 'credit_note', r.number, s.buyer->>'$.gstin', -r.taxable, -r.tax,
                     -r.total
                 FROM sale_returns r JOIN sales s ON s.id = r.sale_id
                 WHERE r.tenant_id = {tenant_id} AND r.branch_id IN ({...branches})
                   AND r.returned_on BETWEEN {from} AND {to}
             ) d
             JOIN branches b ON b.id = d.branch_id
             ORDER BY d.day, d.number LIMIT {LIMIT}"
        )
        .select_as::<DocumentRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct HsnRow {
    hsn_code: Option<String>,
    gst_rate: Decimal,
    quantity: i64,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
}

async fn gst_on_sales(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        from,
        to,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT hsn_code, gst_rate, CAST(SUM(quantity) AS SIGNED) AS quantity, SUM(taxable) AS taxable,
                 SUM(tax) AS tax, SUM(total) AS total
             FROM (
                 SELECT i.hsn_code, i.gst_rate, i.quantity, i.taxable, i.tax, i.total
                 FROM sales s JOIN sale_items i ON i.tenant_id = s.tenant_id AND i.sale_id = s.id
                 WHERE s.tenant_id = {tenant_id} AND s.branch_id IN ({...branches})
                   AND s.sold_on BETWEEN {from} AND {to}
                 UNION ALL
                 SELECT i.hsn_code, i.gst_rate, -r.quantity, -r.taxable, -r.tax, -r.total
                 FROM sale_returns s
                 JOIN sale_return_items r ON r.tenant_id = s.tenant_id AND r.sale_return_id = s.id
                 JOIN sale_items i ON i.id = r.sale_item_id
                 WHERE s.tenant_id = {tenant_id} AND s.branch_id IN ({...branches})
                   AND s.returned_on BETWEEN {from} AND {to}
             ) parts GROUP BY hsn_code, gst_rate ORDER BY hsn_code, gst_rate LIMIT {LIMIT}"
        )
        .select_as::<HsnRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct PurchaseDocumentRow {
    day: Date,
    branch: String,
    supplier: String,
    gstin: Option<String>,
    document: String,
    number: String,
    taxable: Decimal,
    tax: Decimal,
    difference: Decimal,
    total: Decimal,
}

async fn gst_on_purchases(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        from,
        to,
        starts,
        ends,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT d.day, b.name AS branch, s.name AS supplier, s.gstin, d.document, d.number, d.taxable, d.tax,
                 d.difference, d.total
             FROM (
                 SELECT invoiced_on AS day, branch_id, supplier_id, 'supplier_invoice' AS document, invoice_no AS number,
                     taxable, tax, difference, total
                 FROM purchase_invoices
                 WHERE tenant_id = {tenant_id} AND branch_id IN ({...branches}) AND invoiced_on BETWEEN {from} AND {to}
                 UNION ALL
                 SELECT COALESCE(e.entry_date, DATE(r.created_at)), r.branch_id, r.supplier_id, 'return', r.number, -r.taxable, -r.tax, 0, -r.total
                 FROM purchase_returns r
                 LEFT JOIN journal_entries e ON e.tenant_id = r.tenant_id AND e.reference_type = 'purchase_return'
                     AND e.reference_id = r.id
                 WHERE r.tenant_id = {tenant_id} AND r.branch_id IN ({...branches})
                   AND r.created_at >= {starts} AND r.created_at < {ends}
             ) d
             JOIN branches b ON b.id = d.branch_id
             JOIN suppliers s ON s.id = d.supplier_id
             ORDER BY d.day, s.name, d.number LIMIT {LIMIT}"
        )
        .select_as::<PurchaseDocumentRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct PurchaseRow {
    supplier: String,
    medicine: String,
    quantity: i64,
    free_quantity: i64,
    unit: String,
    returned: i64,
    taxable: Decimal,
    tax: Decimal,
}

async fn purchases(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        starts,
        ends,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT s.name AS supplier, m.name AS medicine, l.quantity, l.free_quantity, u.name AS unit, l.returned,
                 l.taxable, l.tax
             FROM (
                 SELECT r.supplier_id, i.medicine_id,
                     CAST(SUM(i.quantity * i.unit_quantity) AS SIGNED) AS quantity,
                     CAST(SUM(i.free_quantity * i.unit_quantity) AS SIGNED) AS free_quantity,
                     CAST(SUM(i.returned) AS SIGNED) AS returned, SUM(i.taxable) AS taxable, SUM(i.tax) AS tax
                 FROM goods_receipts r
                 JOIN goods_receipt_items i ON i.tenant_id = r.tenant_id AND i.goods_receipt_id = r.id
                 WHERE r.tenant_id = {tenant_id} AND r.branch_id IN ({...branches}) AND r.status = 'posted'
                   AND r.posted_at >= {starts} AND r.posted_at < {ends}
                 GROUP BY r.supplier_id, i.medicine_id
             ) l
             JOIN suppliers s ON s.id = l.supplier_id
             JOIN medicines m ON m.id = l.medicine_id
             JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
             ORDER BY s.name, s.id, m.name, m.id LIMIT {LIMIT}"
        )
        .select_as::<PurchaseRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct StockRow {
    branch: String,
    medicine: String,
    batch_no: String,
    expires_on: Date,
    quantity: i64,
    unit: String,
    value: Decimal,
}

async fn stock_value(scope: &Scope, expires_by: Option<Date>) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id, branches, ..
    } = scope;
    values(
        db::query!(
            "SELECT w.name AS branch, m.name AS medicine, b.batch_no, b.expires_on, l.quantity, u.name AS unit, l.value
             FROM (
                 SELECT branch_id, batch_id, CAST(SUM(remaining) AS SIGNED) AS quantity,
                     ROUND(SUM(remaining * unit_cost), 2) AS value
                 FROM cost_layers
                 WHERE tenant_id = {tenant_id} AND branch_id IN ({...branches}) AND remaining > 0
                 GROUP BY branch_id, batch_id
             ) l
             JOIN medicine_batches b ON b.id = l.batch_id
             JOIN medicines m ON m.id = b.medicine_id
             JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
             JOIN branches w ON w.id = l.branch_id
             WHERE {expires_by} IS NULL OR b.expires_on <= {expires_by}
             ORDER BY w.name, m.name, b.expires_on, b.id LIMIT {LIMIT}"
        )
        .select_as::<StockRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct DifferenceRow {
    approved_at: Timestamp,
    branch: String,
    kind: AdjustmentKind,
    medicine: String,
    batch_no: String,
    quantity: i64,
    unit: String,
    reason: String,
    approved_by: Option<String>,
    value: Decimal,
}

async fn stock_differences(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        starts,
        ends,
        ..
    } = scope;
    let (approved, opening) = (AdjustmentStatus::Approved, AdjustmentKind::Opening);
    values(
        db::query!(
            "SELECT a.decided_at AS approved_at, w.name AS branch, a.kind, m.name AS medicine, b.batch_no,
                 CAST(SUM(v.quantity) AS SIGNED) AS quantity, u.name AS unit, a.reason, p.name AS approved_by,
                 ROUND(SUM(v.quantity * c.unit_cost), 2) AS value
             FROM stock_adjustments a
             JOIN stock_movements v ON v.tenant_id = a.tenant_id AND v.reference_type = 'stock_adjustment'
                 AND v.reference_id = a.id
             JOIN cost_layers c ON c.id = v.cost_layer_id
             JOIN medicine_batches b ON b.id = v.batch_id
             JOIN medicines m ON m.id = b.medicine_id
             JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
             JOIN branches w ON w.id = a.branch_id
             LEFT JOIN users p ON p.id = a.decided_by
             WHERE a.tenant_id = {tenant_id} AND a.branch_id IN ({...branches}) AND a.status = {approved}
               AND a.decided_at >= {starts} AND a.decided_at < {ends} AND a.kind <> {opening}
             GROUP BY a.id, a.decided_at, w.name, a.kind, m.name, b.id, b.batch_no, u.name, a.reason, p.name
             ORDER BY a.id, m.name, b.id LIMIT {LIMIT}"
        )
        .select_as::<DifferenceRow>()
        .await?,
    )
}

#[derive(Serialize)]
struct PaymentRow {
    day: Date,
    branch: String,
    mode: Mode,
    received: Decimal,
    paid: Decimal,
    net: Decimal,
}

async fn payments_by_mode(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        from,
        to,
        ..
    } = scope;
    let (received, paid) = (Direction::In, Direction::Out);
    let rows = db::query!(
        "SELECT e.entry_date, b.name, p.mode, SUM(IF(p.direction = {received}, p.amount, 0)),
             SUM(IF(p.direction = {paid}, p.amount, 0))
         FROM journal_entries e
         JOIN payments p ON p.tenant_id = e.tenant_id AND p.id = e.reference_id
         JOIN branches b ON b.id = e.branch_id
         WHERE e.tenant_id = {tenant_id} AND e.branch_id IN ({...branches}) AND e.reference_type = 'payment'
           AND e.entry_date BETWEEN {from} AND {to}
         GROUP BY e.entry_date, b.id, b.name, p.mode ORDER BY e.entry_date, b.name, p.mode LIMIT {LIMIT}"
    )
    .select_as::<(Date, String, Mode, Decimal, Decimal)>()
    .await?;

    values(
        rows.into_iter()
            .map(|(day, branch, mode, received, paid)| PaymentRow {
                net: &received - &paid,
                day,
                branch,
                mode,
                received,
                paid,
            })
            .collect(),
    )
}

#[derive(Serialize, db::FromRow)]
struct DuesRow {
    customer_id: Option<i64>,
    supplier_id: Option<i64>,
    party: String,
    days_30: Decimal,
    days_60: Decimal,
    days_90: Decimal,
    older: Decimal,
    unallocated: Decimal,
    balance: Decimal,
}

/// The balance comes from the books. What the open invoices don't explain is an advance or a credit.
async fn customer_dues(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        today,
        ..
    } = scope;
    values(
        db::query!(
            "WITH paid AS (
                 SELECT sale_id, SUM(amount) AS amount FROM (
                     SELECT a.sale_id, a.amount FROM payment_allocations a
                     WHERE a.tenant_id = {tenant_id} AND a.sale_id IS NOT NULL
                     UNION ALL
                     SELECT r.sale_id, r.total - COALESCE((SELECT SUM(a.amount) FROM payment_allocations a
                                                          WHERE a.sale_return_id = r.id), 0)
                     FROM sale_returns r WHERE r.tenant_id = {tenant_id}
                 ) parts GROUP BY sale_id
             ), dues AS (
                 SELECT s.customer_id, DATEDIFF({today}, s.sold_on) AS age, s.total - COALESCE(p.amount, 0) AS open
                 FROM sales s LEFT JOIN paid p ON p.sale_id = s.id
                 WHERE s.tenant_id = {tenant_id} AND s.branch_id IN ({...branches}) AND s.customer_id IS NOT NULL
             ), ages AS (
                 SELECT customer_id, SUM(IF(age <= 30, open, 0)) AS days_30,
                     SUM(IF(age BETWEEN 31 AND 60, open, 0)) AS days_60,
                     SUM(IF(age BETWEEN 61 AND 90, open, 0)) AS days_90, SUM(IF(age > 90, open, 0)) AS older,
                     SUM(open) AS open
                 FROM dues WHERE open > 0 GROUP BY customer_id
             ), books AS (
                 SELECT l.customer_id, SUM(l.debit - l.credit) AS balance
                 FROM journal_lines l JOIN journal_entries e ON e.id = l.journal_entry_id
                 WHERE l.tenant_id = {tenant_id} AND l.customer_id IS NOT NULL AND e.branch_id IN ({...branches})
                 GROUP BY l.customer_id
             )
             SELECT c.id AS customer_id, NULL AS supplier_id, c.name AS party, COALESCE(a.days_30, 0) AS days_30,
                 COALESCE(a.days_60, 0) AS days_60, COALESCE(a.days_90, 0) AS days_90, COALESCE(a.older, 0) AS older,
                 b.balance - COALESCE(a.open, 0) AS unallocated, b.balance
             FROM books b JOIN customers c ON c.id = b.customer_id LEFT JOIN ages a ON a.customer_id = b.customer_id
             WHERE b.balance <> 0 OR COALESCE(a.open, 0) <> 0
             ORDER BY b.balance DESC, c.id LIMIT {LIMIT}"
        )
        .select_as::<DuesRow>()
        .await?,
    )
}

async fn supplier_dues(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        today,
        ..
    } = scope;
    values(
        db::query!(
            "WITH paid AS (
                 SELECT purchase_invoice_id, SUM(amount) AS amount FROM (
                     SELECT a.purchase_invoice_id, a.amount FROM payment_allocations a
                     WHERE a.tenant_id = {tenant_id} AND a.purchase_invoice_id IS NOT NULL
                     UNION ALL
                     SELECT g.purchase_invoice_id, r.total
                     FROM purchase_returns r JOIN goods_receipts g ON g.id = r.goods_receipt_id
                     WHERE r.tenant_id = {tenant_id} AND g.purchase_invoice_id IS NOT NULL
                 ) parts GROUP BY purchase_invoice_id
             ), dues AS (
                 SELECT i.supplier_id, DATEDIFF({today}, i.invoiced_on) AS age, i.total - COALESCE(p.amount, 0) AS open
                 FROM purchase_invoices i LEFT JOIN paid p ON p.purchase_invoice_id = i.id
                 WHERE i.tenant_id = {tenant_id} AND i.branch_id IN ({...branches})
             ), ages AS (
                 SELECT supplier_id, SUM(IF(age <= 30, open, 0)) AS days_30,
                     SUM(IF(age BETWEEN 31 AND 60, open, 0)) AS days_60,
                     SUM(IF(age BETWEEN 61 AND 90, open, 0)) AS days_90, SUM(IF(age > 90, open, 0)) AS older,
                     SUM(open) AS open
                 FROM dues WHERE open > 0 GROUP BY supplier_id
             ), books AS (
                 SELECT l.supplier_id, SUM(l.credit - l.debit) AS balance
                 FROM journal_lines l JOIN journal_entries e ON e.id = l.journal_entry_id
                 WHERE l.tenant_id = {tenant_id} AND l.supplier_id IS NOT NULL AND e.branch_id IN ({...branches})
                 GROUP BY l.supplier_id
             )
             SELECT NULL AS customer_id, s.id AS supplier_id, s.name AS party, COALESCE(a.days_30, 0) AS days_30,
                 COALESCE(a.days_60, 0) AS days_60, COALESCE(a.days_90, 0) AS days_90, COALESCE(a.older, 0) AS older,
                 b.balance - COALESCE(a.open, 0) AS unallocated, b.balance
             FROM books b JOIN suppliers s ON s.id = b.supplier_id LEFT JOIN ages a ON a.supplier_id = b.supplier_id
             WHERE b.balance <> 0 OR COALESCE(a.open, 0) <> 0
             ORDER BY b.balance DESC, s.id LIMIT {LIMIT}"
        )
        .select_as::<DuesRow>()
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct WardRow {
    ward: String,
    medicine: String,
    issued: i64,
    returned: i64,
    unit: String,
    value: Decimal,
}

async fn ward_consumption(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        starts,
        ends,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT w.name AS ward, m.name AS medicine,
                 CAST(SUM(IF(v.issue_id IS NULL, v.quantity, 0)) AS SIGNED) AS issued,
                 CAST(SUM(IF(v.issue_id IS NULL, 0, v.quantity)) AS SIGNED) AS returned, u.name AS unit,
                 SUM(IF(v.issue_id IS NULL, v.cost, -v.cost)) AS value
             FROM ward_movements v
             JOIN ward_requests r ON r.id = v.ward_request_id
             JOIN wards w ON w.id = r.ward_id
             JOIN medicine_batches b ON b.id = v.batch_id
             JOIN medicines m ON m.id = b.medicine_id
             JOIN medicine_units u ON u.medicine_id = m.id AND u.quantity = 1
             WHERE v.tenant_id = {tenant_id} AND r.branch_id IN ({...branches})
               AND v.created_at >= {starts} AND v.created_at < {ends}
             GROUP BY w.id, w.name, m.id, m.name, u.name ORDER BY w.name, m.name, m.id LIMIT {LIMIT}"
        )
        .select_as::<WardRow>()
        .await?,
    )
}

#[derive(Serialize)]
struct AccountRow {
    account: Account,
    kind: AccountKind,
    amount: Decimal,
}

async fn profit_and_loss(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        branches,
        from,
        to,
        ..
    } = scope;
    let sums = db::query!(
        "SELECT l.account, SUM(l.credit - l.debit)
         FROM journal_entries e JOIN journal_lines l ON l.tenant_id = e.tenant_id AND l.journal_entry_id = e.id
         WHERE e.tenant_id = {tenant_id} AND e.branch_id IN ({...branches}) AND e.entry_date BETWEEN {from} AND {to}
         GROUP BY l.account"
    )
    .select_as::<(Account, Decimal)>()
    .await?;

    values(
        Account::VARIANTS
            .iter()
            .filter(|account| matches!(account.kind(), AccountKind::Income | AccountKind::Expense))
            .filter_map(|account| sums.iter().find(|(found, _)| found == account))
            .map(|(account, amount)| AccountRow {
                account: *account,
                kind: account.kind(),
                amount: amount.clone(),
            })
            .collect(),
    )
}

async fn scheduled_medicines(scope: &Scope) -> laravel::Result<Vec<Value>> {
    values(
        register_rows(RegisterPart {
            tenant_id: scope.tenant_id,
            branches: &scope.branches,
            from: scope.from,
            to: scope.to,
            before: i64::MAX,
            limit: LIMIT,
        })
        .await?,
    )
}

#[derive(Serialize, db::FromRow)]
struct EventRow {
    created_at: Timestamp,
    branch: Option<String>,
    actor: Option<String>,
    action: String,
    target: Option<String>,
    details: Option<String>,
    ip_address: Option<String>,
}

async fn audit_trail(scope: &Scope) -> laravel::Result<Vec<Value>> {
    let Scope {
        tenant_id,
        starts,
        ends,
        ..
    } = scope;
    values(
        db::query!(
            "SELECT a.created_at, b.name AS branch, u.name AS actor, a.action,
                 CONCAT_WS(' ', a.target_type, a.target_id) AS target, CAST(a.details AS CHAR) AS details, a.ip_address
             FROM audit_events a
             LEFT JOIN branches b ON b.id = a.branch_id
             LEFT JOIN users u ON u.id = a.actor_user_id
             WHERE a.tenant_id = {tenant_id} AND a.created_at >= {starts} AND a.created_at < {ends}
             ORDER BY a.id LIMIT {LIMIT}"
        )
        .select_as::<EventRow>()
        .await?,
    )
}
