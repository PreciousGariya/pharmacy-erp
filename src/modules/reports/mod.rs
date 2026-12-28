//! Reports and their exports. Design: docs/adr/006-reports.md
//!
//! The screen, the totals and the exports all use [`Report::rows`], so they can't differ.
pub mod exports;
mod forecast;
pub mod handlers;
mod queries;

use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::money;

/// More rows than this need a shorter period.
pub const MOST_ROWS: usize = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Report {
    SalesByDay,
    SalesByMedicine,
    SalesDocuments,
    GstOnSales,
    GstOnPurchases,
    Purchases,
    StockValue,
    ExpiringStock,
    ReorderForecast,
    StockDifferences,
    PaymentsByMode,
    CustomerDues,
    SupplierDues,
    WardConsumption,
    ProfitAndLoss,
    ScheduledMedicines,
    AuditTrail,
}

/// Which dates a report needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dates {
    Period,
    /// Everything up to the last date.
    Until,
    /// As things are now.
    Now,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    /// A key such as `schedule_h1`.
    Words,
    Date,
    Time,
    Percent,
    /// A number that makes no sense added up.
    Number,
    Count,
    Money,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Column {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    /// Only for those who may see what goods cost.
    #[serde(skip)]
    pub cost: bool,
}

const fn column(key: &'static str, label: &'static str, kind: Kind) -> Column {
    Column {
        key,
        label,
        kind,
        cost: false,
    }
}

const fn cost(key: &'static str, label: &'static str, kind: Kind) -> Column {
    Column {
        key,
        label,
        kind,
        cost: true,
    }
}

impl Report {
    pub fn title(self) -> &'static str {
        match self {
            Self::SalesByDay => "Sales by day",
            Self::SalesByMedicine => "Sales and margin by medicine",
            Self::SalesDocuments => "Invoices and credit notes",
            Self::GstOnSales => "GST on sales by HSN code",
            Self::GstOnPurchases => "GST on purchases",
            Self::Purchases => "Goods received",
            Self::StockValue => "Stock value",
            Self::ExpiringStock => "Expiring stock",
            Self::ReorderForecast => "Reorder forecast",
            Self::StockDifferences => "Stock differences",
            Self::PaymentsByMode => "Payments by day",
            Self::CustomerDues => "What customers owe",
            Self::SupplierDues => "What we owe suppliers",
            Self::WardConsumption => "Ward consumption",
            Self::ProfitAndLoss => "Profit and loss",
            Self::ScheduledMedicines => "Scheduled medicines dispensed",
            Self::AuditTrail => "Audit trail",
        }
    }

    /// What the figures mean, for the person who reads them.
    pub fn about(self) -> &'static str {
        match self {
            Self::SalesByDay => "Invoices less credit notes, each on its own date. Amounts equal the books.",
            Self::SalesByMedicine => {
                "Sales less returns. The margin is the amount without GST less what the goods cost."
            }
            Self::SalesDocuments => "Every invoice and credit note. Credit notes are below zero.",
            Self::GstOnSales => "Invoices less credit notes. An accountant must check it before filing.",
            Self::GstOnPurchases => {
                "Supplier invoices and returns to suppliers. An accountant must check it before filing."
            }
            Self::Purchases => "Goods received on approved receipts, without GST, before later returns.",
            Self::StockValue => "What the stock in hand cost, as it is now. Goods between branches aren't in it.",
            Self::ExpiringStock => "Stock in hand that expires by the date, with what has expired already.",
            Self::ReorderForecast => {
                "What to order for 30 days of stock and 7 days of delivery, from the average use of up to 90 days. It knows no seasons and no days without stock. Compare what it would have expected of the last 30 days with what was used."
            }
            Self::StockDifferences => "Approved counts, corrections and disposals.",
            Self::PaymentsByMode => "Confirmed payments on the date they entered the books.",
            Self::CustomerDues => "Unpaid invoices by age in days since the sale, as it is now.",
            Self::SupplierDues => "Unpaid supplier invoices by age in days since their date, as it is now.",
            Self::WardConsumption => "Goods issued to wards less what came back. The cost equals the books.",
            Self::ProfitAndLoss => "Income less expenses from the books. Expenses are below zero.",
            Self::ScheduledMedicines => "Holds patient data: each viewing and export is recorded.",
            Self::AuditTrail => "Who did what, for the whole organization.",
        }
    }

    pub fn dates(self) -> Dates {
        match self {
            Self::StockValue | Self::ReorderForecast | Self::CustomerDues | Self::SupplierDues => Dates::Now,
            Self::ExpiringStock => Dates::Until,
            _ => Dates::Period,
        }
    }

    /// The permissions needed in every branch of the report.
    fn needs(self) -> &'static [Permission] {
        use Permission::*;

        match self {
            Self::GstOnPurchases | Self::Purchases => &[ReportsView, FinanceCostView],
            Self::PaymentsByMode | Self::CustomerDues | Self::SupplierDues => &[ReportsView, PaymentsApprove],
            Self::ProfitAndLoss => &[ReportsView, PaymentsApprove, FinanceCostView],
            Self::ScheduledMedicines => &[ReportsView, PrescriptionsView],
            Self::AuditTrail => &[ReportsView, AuditView],
            // Buyers need it, and it shows no money...
            Self::ReorderForecast => &[InventoryView],
            _ => &[ReportsView],
        }
    }

    pub fn holds_patient_data(self) -> bool {
        self == Self::ScheduledMedicines
    }

    fn all_columns(self) -> &'static [Column] {
        use Kind::*;

        const DAY: Column = column("day", "Date", Date);
        const BRANCH: Column = column("branch", "Branch", Text);
        const MEDICINE: Column = column("medicine", "Medicine", Text);
        const UNIT: Column = column("unit", "Unit", Text);
        const TAXABLE: Column = column("taxable", "Without GST", Money);
        const TAX: Column = column("tax", "GST", Money);
        const TOTAL: Column = column("total", "Total", Money);
        const DOCUMENT: Column = column("document", "Document", Words);
        const NUMBER: Column = column("number", "Number", Text);
        const GSTIN: Column = column("gstin", "GSTIN", Text);
        const AGES: [Column; 7] = [
            column("party", "Name", Text),
            column("days_30", "0 to 30 days", Money),
            column("days_60", "31 to 60 days", Money),
            column("days_90", "61 to 90 days", Money),
            column("older", "Over 90 days", Money),
            column("unallocated", "Advances and credit", Money),
            column("balance", "Balance", Money),
        ];
        const STOCK: [Column; 7] = [
            BRANCH,
            MEDICINE,
            column("batch_no", "Batch", Text),
            column("expires_on", "Expires", Date),
            column("quantity", "Quantity", Number),
            UNIT,
            cost("value", "Cost", Money),
        ];

        match self {
            Self::SalesByDay => {
                const {
                    &[
                        DAY,
                        BRANCH,
                        column("invoices", "Invoices", Count),
                        column("credit_notes", "Credit notes", Count),
                        column("discount", "Discount given", Money),
                        TAXABLE,
                        TAX,
                        TOTAL,
                    ]
                }
            }
            Self::SalesByMedicine => {
                const {
                    &[
                        MEDICINE,
                        column("quantity", "Quantity", Number),
                        UNIT,
                        TAXABLE,
                        TAX,
                        TOTAL,
                        cost("cost", "Cost", Money),
                        cost("margin", "Margin", Money),
                        cost("margin_percent", "Margin %", Percent),
                    ]
                }
            }
            Self::SalesDocuments => const { &[DAY, BRANCH, DOCUMENT, NUMBER, GSTIN, TAXABLE, TAX, TOTAL] },
            Self::GstOnSales => {
                const {
                    &[
                        column("hsn_code", "HSN code", Text),
                        column("gst_rate", "GST %", Percent),
                        column("quantity", "Quantity", Number),
                        TAXABLE,
                        TAX,
                        TOTAL,
                    ]
                }
            }
            Self::GstOnPurchases => {
                const {
                    &[
                        DAY,
                        BRANCH,
                        column("supplier", "Supplier", Text),
                        GSTIN,
                        DOCUMENT,
                        NUMBER,
                        TAXABLE,
                        TAX,
                        column("difference", "Rounding", Money),
                        TOTAL,
                    ]
                }
            }
            Self::Purchases => {
                const {
                    &[
                        column("supplier", "Supplier", Text),
                        MEDICINE,
                        column("quantity", "Quantity", Number),
                        column("free_quantity", "Free", Number),
                        UNIT,
                        column("returned", "Sent back later", Number),
                        TAXABLE,
                        TAX,
                    ]
                }
            }
            Self::StockValue | Self::ExpiringStock => const { &STOCK },
            Self::ReorderForecast => {
                const {
                    &[
                        BRANCH,
                        MEDICINE,
                        column("suggested", "Order", Number),
                        UNIT,
                        column("available", "In stock", Number),
                        column("on_order", "On order", Number),
                        column("days_left", "Days left", Number),
                        column("used", "Used in 90 days", Number),
                        column("expected", "Expected, last 30 days", Number),
                        column("actual", "Used, last 30 days", Number),
                    ]
                }
            }
            Self::StockDifferences => {
                const {
                    &[
                        column("approved_at", "Approved", Time),
                        BRANCH,
                        column("kind", "Kind", Words),
                        MEDICINE,
                        column("batch_no", "Batch", Text),
                        column("quantity", "Difference", Number),
                        UNIT,
                        column("reason", "Reason", Text),
                        column("approved_by", "Approved by", Text),
                        cost("value", "Cost", Money),
                    ]
                }
            }
            Self::PaymentsByMode => {
                const {
                    &[
                        DAY,
                        BRANCH,
                        column("mode", "Mode", Words),
                        column("received", "Received", Money),
                        column("paid", "Paid out", Money),
                        column("net", "Net", Money),
                    ]
                }
            }
            Self::CustomerDues | Self::SupplierDues => const { &AGES },
            Self::WardConsumption => {
                const {
                    &[
                        column("ward", "Ward", Text),
                        MEDICINE,
                        column("issued", "Issued", Number),
                        column("returned", "Came back", Number),
                        UNIT,
                        cost("value", "Cost", Money),
                    ]
                }
            }
            Self::ProfitAndLoss => {
                const {
                    &[
                        column("account", "Account", Words),
                        column("kind", "Kind", Words),
                        column("amount", "Amount", Money),
                    ]
                }
            }
            Self::ScheduledMedicines => {
                const {
                    &[
                        column("sold_on", "Date", Date),
                        column("sale_number", "Number", Text),
                        column("classification", "Class", Words),
                        column("medicine_name", "Medicine", Text),
                        column("batch_no", "Batch", Text),
                        column("quantity", "Quantity", Number),
                        column("returned", "Returned", Number),
                        column("base_unit", "Unit", Text),
                        column("patient_name", "Patient", Text),
                        column("patient_address", "Address", Text),
                        column("prescriber_name", "Prescriber", Text),
                        column("prescriber_registration", "Registration", Text),
                        column("prescription_number", "Prescription", Text),
                        column("prescribed_on", "Prescribed", Date),
                        column("verified_by", "Checked by", Text),
                        column("dispensed_by", "Dispensed by", Text),
                    ]
                }
            }
            Self::AuditTrail => {
                const {
                    &[
                        column("created_at", "Time", Time),
                        BRANCH,
                        column("actor", "Person", Text),
                        column("action", "Action", Text),
                        column("target", "Record", Text),
                        column("details", "Details", Text),
                        column("ip_address", "Address", Text),
                    ]
                }
            }
        }
    }

    pub fn columns(self, with_cost: bool) -> Vec<Column> {
        self.all_columns()
            .iter()
            .filter(|column| with_cost || !column.cost)
            .copied()
            .collect()
    }
}

#[laravel::input]
#[derive(Clone, Copy, Serialize)]
pub struct Period {
    pub from: Date,
    pub to: Date,
}

/// What one person may see of a report.
#[derive(Clone, Debug)]
pub struct Scope {
    pub tenant_id: i64,
    pub branches: Vec<i64>,
    pub from: Date,
    pub to: Date,
    pub today: Date,
    pub timezone: String,
    /// When the period begins and ends where the tenant is.
    pub starts: Timestamp,
    pub ends: Timestamp,
    pub with_cost: bool,
}

/// The branches of a report: the selected one, or all in which the member may see it.
pub fn branches(tenancy: &Tenancy, report: Report, all: bool, export: bool) -> Vec<i64> {
    tenancy
        .branches()
        .iter()
        .copied()
        .filter(|&id| all || tenancy.branch() == Some(id))
        .filter(|&id| allows(tenancy, report, id, export))
        .collect()
}

fn allows(tenancy: &Tenancy, report: Report, branch_id: i64, export: bool) -> bool {
    report.needs().iter().all(|&need| tenancy.can_in(need, branch_id))
        && (!export || tenancy.can_in(Permission::ReportsExport, branch_id))
        // The trail isn't divided by branch...
        && (report != Report::AuditTrail || tenancy.can(Permission::AuditView))
}

/// Fails with a 403 unless the member may see the report in each of the branches.
pub fn scope(
    tenancy: &Tenancy,
    report: Report,
    branches: Vec<i64>,
    period: Period,
    export: bool,
) -> laravel::Result<Scope> {
    laravel::abort_unless(
        !branches.is_empty() && branches.iter().all(|&id| allows(tenancy, report, id, export)),
        403,
    )?;
    if period.from > period.to {
        invalid!(to => "The last day comes before the first.");
    }
    if report.dates() == Dates::Period && (period.to - period.from).get_days() > 366 {
        invalid!(to => "Choose a year or less.");
    }
    let (starts, ends) = tenancy.bounds(period.from, period.to)?;

    Ok(Scope {
        tenant_id: tenancy.tenant_id,
        with_cost: branches
            .iter()
            .all(|&id| tenancy.can_in(Permission::FinanceCostView, id)),
        branches,
        from: period.from,
        to: period.to,
        today: tenancy.today()?,
        timezone: tenancy.timezone.clone(),
        starts,
        ends,
    })
}

/// The sum of each amount and count, by column. The other columns have none.
pub fn totals(columns: &[Column], rows: &[Value]) -> laravel::Result<Vec<Option<Decimal>>> {
    columns
        .iter()
        .map(|column| {
            if !matches!(column.kind, Kind::Count | Kind::Money) {
                return Ok(None);
            }
            let mut sum = money::zero();
            for row in rows {
                sum += number(&row[column.key])?;
            }

            Ok(Some(sum))
        })
        .collect()
}

fn number(value: &Value) -> laravel::Result<Decimal> {
    Ok(match value {
        Value::String(text) => text.parse()?,
        Value::Number(number) => number.to_string().parse()?,
        _ => money::zero(),
    })
}
