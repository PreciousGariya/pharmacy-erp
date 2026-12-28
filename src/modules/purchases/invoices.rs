use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::accounting::{self, Account, Entry, Party, credit, debit};
use crate::modules::batches::days_after;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, suppliers};
use crate::shared::{money, sequences};

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewInvoice {
    supplier_id: i64,
    #[transform(uppercase)]
    #[validate(required, max_length(50))]
    invoice_no: String,
    invoiced_on: Date,
    /// The total printed on the supplier's invoice.
    total: Decimal,
    /// The posted receipts it charges for.
    #[validate(min_items(1), max_items(100))]
    receipt_ids: Vec<i64>,
    /// Why the total differs from the goods received.
    #[validate(max_length(500))]
    notes: Option<String>,
}

/// Matches a supplier's invoice with goods that arrived. It moves no stock.
pub async fn store(tenancy: Tenancy, Valid(input): Valid<NewInvoice>) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PurchaseCreate)?);
    money::check(&input.total, 2)?;
    if input.invoiced_on > tenancy.today()? {
        invalid!(invoiced_on => "The invoice date is in the future.");
    }
    let mut receipt_ids = input.receipt_ids.clone();
    receipt_ids.sort_unstable();
    receipt_ids.dedup();

    let id = db::transaction(async |_| {
        let supplier = suppliers::active(tenant_id, input.supplier_id).await?;
        let receipts = db::query!(
            "SELECT id, taxable, tax FROM goods_receipts
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND supplier_id = {supplier.id}
               AND status = 'posted' AND purchase_invoice_id IS NULL AND id IN ({...receipt_ids})
             ORDER BY id FOR UPDATE"
        )
        .select_as::<(i64, Decimal, Decimal)>()
        .await?;
        if receipts.len() != receipt_ids.len() {
            invalid!(receipt_ids => "Choose posted receipts of this supplier that have no invoice yet.");
        }

        let (mut taxable, mut tax) = (money::zero(), money::zero());
        for (_, receipt_taxable, receipt_tax) in &receipts {
            taxable += receipt_taxable;
            tax += receipt_tax;
        }
        let difference = &input.total - &(&taxable + &tax);
        // Suppliers round to the rupee. More than that is a mistake or needs an approver's reason...
        if difference.abs() >= Decimal::from(1)
            && (input.notes.is_none() || !tenancy.can_in(Permission::PurchaseApprove, branch_id))
        {
            let expected = &taxable + &tax;
            invalid!(total => format!(
                "The goods received come to {expected}. An approver may accept another total with a note."
            ));
        }

        let year = sequences::financial_year(input.invoiced_on);
        let (due_on, now) = (days_after(input.invoiced_on, supplier.credit_days)?, laravel::now());
        let inserted = db::query!(
            "INSERT INTO purchase_invoices (tenant_id, branch_id, supplier_id, invoice_no, financial_year,
                 invoiced_on, due_on, taxable, tax, difference, total, notes, posted_by, created_at)
             VALUES ({tenant_id}, {branch_id}, {supplier.id}, {input.invoice_no}, {year}, {input.invoiced_on},
                 {due_on}, {taxable}, {tax}, {difference}, {input.total}, {input.notes}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await;
        let id = match inserted {
            Err(error) if db::is_unique_violation(&error) => {
                invalid!(invoice_no => "This supplier's invoice was already entered this financial year.")
            }
            other => other?.or_abort(500)?,
        };
        db::query!(
            "UPDATE goods_receipts SET purchase_invoice_id = {id}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id IN ({...receipt_ids})"
        )
        .update()
        .await?;
        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: tenancy.today()?,
            reference_type: "purchase_invoice",
            reference_id: Some(id),
            narration: &format!("Supplier invoice {}", input.invoice_no),
        };
        accounting::post(
            entry,
            &[
                debit(Account::GoodsNotInvoiced, &taxable),
                debit(Account::GstInput, &tax),
                debit(Account::PurchaseDifferences, &difference),
                credit(Account::Payable, &input.total).of(Some(Party::Supplier(supplier.id))),
            ],
        )
        .await?;
        audit::record(
            tenancy
                .event("purchase_invoice.posted")
                .branch(branch_id)
                .target("purchase_invoice", id)
                .details(json!({ "invoice": input, "difference": difference })),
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
    supplier_id: i64,
    supplier: String,
    invoice_no: String,
    invoiced_on: Date,
    due_on: Date,
    taxable: Decimal,
    tax: Decimal,
    difference: Decimal,
    total: Decimal,
    notes: Option<String>,
}

#[laravel::query]
pub struct Page {
    pub before: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (
        tenancy.tenant_id,
        tenancy.here_any(&[Permission::PurchaseCreate, Permission::FinanceCostView])?,
    );
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT i.id, i.supplier_id, s.name AS supplier, i.invoice_no, i.invoiced_on, i.due_on, i.taxable, i.tax,
             i.difference, i.total, i.notes
         FROM purchase_invoices i JOIN suppliers s ON s.id = i.supplier_id
         WHERE i.tenant_id = {tenant_id} AND i.branch_id = {branch_id} AND i.id < {before}
         ORDER BY i.id DESC LIMIT 51"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 50;
    rows.truncate(50);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({ "data": rows, "next_before": next })))
}
