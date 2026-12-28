use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Direction, Document, Mode, PaymentStatus, Tender, allocate, open_amount, record};
use crate::modules::accounting::handlers::Page;
use crate::modules::accounting::{Party, balance};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, customers, suppliers};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::money;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Sale,
    PurchaseInvoice,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Share {
    document: DocumentKind,
    id: i64,
    amount: Decimal,
}

impl Share {
    fn document(&self) -> Document {
        match self.document {
            DocumentKind::Sale => Document::Sale(self.id),
            DocumentKind::PurchaseInvoice => Document::PurchaseInvoice(self.id),
        }
    }
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewPayment {
    direction: Direction,
    /// Either a customer or a supplier.
    customer_id: Option<i64>,
    supplier_id: Option<i64>,
    tender: Tender,
    /// What it settles. The rest is an advance.
    #[validate(max_items(100))]
    allocations: Vec<Share>,
}

/// Money from or to someone with an account.
pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewPayment>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let party = match (input.customer_id, input.supplier_id) {
        (Some(id), None) => Party::Customer(id),
        (None, Some(id)) => Party::Supplier(id),
        _ => invalid!(customer_id => "Choose a customer or a supplier."),
    };
    let permission = match (party, input.direction) {
        (Party::Customer(_), Direction::In) => Permission::PaymentsCollect,
        (Party::Customer(_), Direction::Out) => Permission::PaymentsRefund,
        (Party::Supplier(_), _) => Permission::PaymentsApprove,
    };
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(permission)?);
    input.tender.check()?;

    let id = once(&tenancy, "payment", &key, &input, async {
        match party {
            Party::Customer(id) => {
                customers::lock_active(tenant_id, id).await?;
            }
            Party::Supplier(id) => {
                suppliers::active(tenant_id, id).await?;
            }
        }
        // Only an advance can be given back this way. Returned goods have their own refund...
        if matches!(party, Party::Customer(_)) && input.direction == Direction::Out {
            let advance = money::zero() - balance(tenant_id, party).await?;
            if input.tender.amount > advance {
                laravel::abort!(409, "This is more than the customer's advance.");
            }
        }
        let id = record(&tenancy, branch_id, input.direction, &input.tender, Some(party)).await?;
        for share in &input.allocations {
            allocate(tenant_id, branch_id, id, share.document(), &share.amount).await?;
        }
        audit::record(
            tenancy
                .event("payment.recorded")
                .branch(branch_id)
                .target("payment", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

/// Settles a document with what an earlier payment has left.
pub async fn store_allocation(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    key: IdempotencyKey,
    Valid(input): Valid<Share>,
) -> laravel::Result<StatusCode> {
    let branch_id = match input.document {
        DocumentKind::Sale => tenancy.here_any(&[Permission::PaymentsCollect, Permission::PaymentsApprove])?,
        DocumentKind::PurchaseInvoice => tenancy.here(Permission::PaymentsApprove)?,
    };
    let tenant_id = tenancy.tenant_id;

    once(&tenancy, "allocation", &key, &json!([id, input]), async {
        allocate(tenant_id, branch_id, id, input.document(), &input.amount).await?;
        audit::record(
            tenancy
                .event("payment.allocated")
                .branch(branch_id)
                .target("payment", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Gives money back for returned goods, at most what was paid for them.
pub async fn refund(
    tenancy: Tenancy,
    Params(return_id): Params<i64>,
    key: IdempotencyKey,
    Valid(input): Valid<Tender>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsRefund)?);
    input.check()?;

    let id = once(&tenancy, "refund", &key, &json!([return_id, input]), async {
        let document = Document::SaleReturn(return_id);
        let (_, party) = open_amount(tenant_id, branch_id, document).await?;
        let id = record(&tenancy, branch_id, Direction::Out, &input, party).await?;
        allocate(tenant_id, branch_id, id, document, &input.amount).await?;
        audit::record(
            tenancy
                .event("payment.refunded")
                .branch(branch_id)
                .target("payment", id)
                .details(json!({ "sale_return_id": return_id, "refund": input })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::query]
pub struct Whose {
    customer_id: Option<i64>,
    supplier_id: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct OpenRow {
    id: i64,
    number: String,
    dated: Date,
    total: Decimal,
    open: Decimal,
}

/// The unpaid sales of a customer or invoices of a supplier in this branch, oldest first.
pub async fn open_documents(tenancy: Tenancy, Query(whose): Query<Whose>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (
        tenancy.tenant_id,
        tenancy.here_any(&[Permission::PaymentsCollect, Permission::PaymentsApprove])?,
    );
    let rows = match (whose.customer_id, whose.supplier_id) {
        (Some(customer_id), None) => {
            db::query!(
                "SELECT * FROM (
                     SELECT s.id, s.number, s.sold_on AS dated, s.total, s.total
                         - COALESCE((SELECT SUM(a.amount) FROM payment_allocations a WHERE a.sale_id = s.id), 0)
                         - COALESCE((SELECT SUM(r.total) FROM sale_returns r WHERE r.sale_id = s.id), 0)
                         + COALESCE((SELECT SUM(a.amount) FROM payment_allocations a
                                     JOIN sale_returns r ON r.id = a.sale_return_id WHERE r.sale_id = s.id), 0) AS open
                     FROM sales s
                     WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.customer_id = {customer_id}
                 ) AS documents WHERE open > 0 ORDER BY dated, id LIMIT 200"
            )
            .select_as::<OpenRow>()
            .await?
        }
        (None, Some(supplier_id)) => {
            tenancy.here(Permission::PaymentsApprove)?;
            db::query!(
                "SELECT * FROM (
                     SELECT i.id, i.invoice_no AS number, i.due_on AS dated, i.total, i.total
                         - COALESCE((SELECT SUM(a.amount) FROM payment_allocations a
                                     WHERE a.purchase_invoice_id = i.id), 0)
                         - COALESCE((SELECT SUM(p.total) FROM purchase_returns p
                                     JOIN goods_receipts g ON g.id = p.goods_receipt_id
                                     WHERE g.purchase_invoice_id = i.id), 0) AS open
                     FROM purchase_invoices i
                     WHERE i.tenant_id = {tenant_id} AND i.branch_id = {branch_id} AND i.supplier_id = {supplier_id}
                 ) AS documents WHERE open > 0 ORDER BY dated, id LIMIT 200"
            )
            .select_as::<OpenRow>()
            .await?
        }
        _ => invalid!(customer_id => "Choose a customer or a supplier."),
    };

    Ok(Json(json!({ "data": rows })))
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    direction: Direction,
    mode: Mode,
    status: PaymentStatus,
    amount: Decimal,
    allocated: Decimal,
    customer_id: Option<i64>,
    supplier_id: Option<i64>,
    party: Option<String>,
    reference: Option<String>,
    /// The provider reported another amount or currency than was asked for.
    mismatch: bool,
    created_at: Timestamp,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsApprove)?);
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT p.id, p.direction, p.mode, p.status, p.amount,
             COALESCE((SELECT SUM(a.amount) FROM payment_allocations a WHERE a.payment_id = p.id), 0) AS allocated,
             p.customer_id, p.supplier_id, COALESCE(c.name, s.name) AS party, COALESCE(p.reference, p.provider_reference) AS reference,
             EXISTS (SELECT 1 FROM payment_events e WHERE e.payment_id = p.id AND e.outcome = 'mismatch') AS mismatch,
             p.created_at
         FROM payments p
         LEFT JOIN customers c ON c.id = p.customer_id
         LEFT JOIN suppliers s ON s.id = p.supplier_id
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
