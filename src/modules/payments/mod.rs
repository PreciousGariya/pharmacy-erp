//! Money in and out, what it settles, and the cash shifts it passes through.
//! Design: docs/adr/004-money-and-journal.md
pub mod gateway;
pub mod handlers;
pub mod shifts;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

use crate::modules::accounting::{self, Account, Entry, Party, credit, debit};
use crate::modules::tenants::Tenancy;
use crate::shared::money;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    In,
    Out,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Cash,
    /// Seen as paid in the shop's own UPI app.
    Upi,
    /// Approved on the shop's own card terminal.
    Card,
    BankTransfer,
    /// Through a payment provider, which confirms it later. Nobody can enter one as paid.
    Online,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
    /// Asked for, but not confirmed. It counts for nothing.
    Pending,
    Captured,
    Failed,
}

/// The document a payment settles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Document {
    Sale(i64),
    /// Money given back for returned goods.
    SaleReturn(i64),
    PurchaseInvoice(i64),
}

#[laravel::input]
#[derive(Clone, Serialize)]
#[validate(authenticated)]
pub struct Tender {
    pub mode: Mode,
    pub amount: Decimal,
    /// The cash handed over, when it was more.
    pub tendered: Option<Decimal>,
    /// The number the terminal, the UPI app or the bank showed. Needed for all but cash.
    #[validate(max_length(100))]
    pub reference: Option<String>,
}

impl Tender {
    pub fn check(&self) -> laravel::Result<()> {
        money::check(&self.amount, 2)?;
        if self.amount <= money::zero() {
            invalid!(payments => "Enter an amount for each payment.");
        }
        if self.mode == Mode::Online {
            invalid!(payments => "An online payment is confirmed by its provider, not by hand.");
        }
        if self.mode != Mode::Cash && self.reference.is_none() {
            invalid!(payments => "Enter the reference that the terminal, the UPI app or the bank shows.");
        }
        if let Some(tendered) = &self.tendered {
            money::check(tendered, 2)?;
            if self.mode != Mode::Cash || *tendered < self.amount {
                invalid!(payments => "The cash handed over is less than the amount.");
            }
        }

        Ok(())
    }
}

/// Records money that changed hands and books it. Cash needs the user's open shift. Call it in a
/// transaction, then [`allocate`] it.
pub async fn record(
    tenancy: &Tenancy,
    branch_id: i64,
    direction: Direction,
    tender: &Tender,
    party: Option<Party>,
) -> laravel::Result<i64> {
    let (tenant_id, status, now) = (tenancy.tenant_id, PaymentStatus::Captured, laravel::now());
    let shift_id = match tender.mode {
        Mode::Cash => Some(shifts::current(tenant_id, branch_id, tenancy.user_id).await?),
        _ => None,
    };
    let (customer_id, supplier_id) = (party.and_then(Party::customer), party.and_then(Party::supplier));
    let id = db::query!(
        "INSERT INTO payments (tenant_id, branch_id, direction, mode, status, amount, tendered, reference, customer_id,
             supplier_id, cash_shift_id, created_by, created_at, updated_at)
         VALUES ({tenant_id}, {branch_id}, {direction}, {tender.mode}, {status}, {tender.amount}, {tender.tendered},
             {tender.reference}, {customer_id}, {supplier_id}, {shift_id}, {tenancy.user_id}, {now}, {now})"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)?;
    let entry = Entry {
        tenant_id,
        branch_id,
        posted_by: Some(tenancy.user_id),
        date: tenancy.today()?,
        reference_type: "payment",
        reference_id: Some(id),
        narration: match direction {
            Direction::In => "Payment received",
            Direction::Out => "Payment made",
        },
    };
    book(entry, direction, tender.mode, &tender.amount, party).await?;

    Ok(id)
}

async fn book(
    entry: Entry<'_>,
    direction: Direction,
    mode: Mode,
    amount: &Decimal,
    party: Option<Party>,
) -> laravel::Result<()> {
    let place = if mode == Mode::Cash {
        Account::Cash
    } else {
        Account::Bank
    };
    let owed = party.map_or(Account::Receivable, Party::account);
    let lines = match direction {
        Direction::In => [debit(place, amount), credit(owed, amount).of(party)],
        Direction::Out => [debit(owed, amount).of(party), credit(place, amount)],
    };
    accounting::post(entry, &lines).await?;

    Ok(())
}

/// What a document still takes, and whose it is. Locks the document.
///
/// For a sale that is what the customer owes on it, for a supplier's invoice what the pharmacy owes,
/// and for a return what may still be given back in money: never more than was paid.
pub async fn open_amount(
    tenant_id: i64,
    branch_id: i64,
    document: Document,
) -> laravel::Result<(Decimal, Option<Party>)> {
    match document {
        Document::Sale(id) => {
            let (total, customer_id) = db::query!(
                "SELECT total, customer_id FROM sales
                 WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
            )
            .select_one_as::<(Decimal, Option<i64>)>()
            .await?
            .or_abort(404)?;
            let settled = db::query!(
                "SELECT COALESCE((SELECT SUM(amount) FROM payment_allocations
                                  WHERE tenant_id = {tenant_id} AND sale_id = {id}), 0)
                      + COALESCE((SELECT SUM(total) FROM sale_returns
                                  WHERE tenant_id = {tenant_id} AND sale_id = {id}), 0)
                      - COALESCE((SELECT SUM(a.amount) FROM payment_allocations a
                                  JOIN sale_returns r ON r.id = a.sale_return_id
                                  WHERE a.tenant_id = {tenant_id} AND r.sale_id = {id}), 0)"
            )
            .scalar::<Decimal>()
            .await?
            .or_abort(500)?;

            Ok((total - settled, customer_id.map(Party::Customer)))
        }
        Document::SaleReturn(id) => {
            let (total, sale_id) = db::query!(
                "SELECT total, sale_id FROM sale_returns
                 WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id}"
            )
            .select_one_as::<(Decimal, i64)>()
            .await?
            .or_abort(404)?;
            let (owed, party) = Box::pin(open_amount(tenant_id, branch_id, Document::Sale(sale_id))).await?;
            let refunded = db::query!(
                "SELECT COALESCE(SUM(amount), 0) FROM payment_allocations
                 WHERE tenant_id = {tenant_id} AND sale_return_id = {id}"
            )
            .scalar::<Decimal>()
            .await?
            .or_abort(500)?;
            let overpaid = money::zero() - owed;

            Ok(((total - refunded).min(overpaid).max(money::zero()), party))
        }
        Document::PurchaseInvoice(id) => {
            let (total, supplier_id) = db::query!(
                "SELECT total, supplier_id FROM purchase_invoices
                 WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
            )
            .select_one_as::<(Decimal, i64)>()
            .await?
            .or_abort(404)?;
            let settled = db::query!(
                "SELECT COALESCE((SELECT SUM(amount) FROM payment_allocations
                                  WHERE tenant_id = {tenant_id} AND purchase_invoice_id = {id}), 0)
                      + COALESCE((SELECT SUM(p.total) FROM purchase_returns p
                                  JOIN goods_receipts g ON g.id = p.goods_receipt_id
                                  WHERE p.tenant_id = {tenant_id} AND g.purchase_invoice_id = {id}), 0)"
            )
            .scalar::<Decimal>()
            .await?
            .or_abort(500)?;

            Ok((total - settled, Some(Party::Supplier(supplier_id))))
        }
    }
}

/// Settles part of a document with a captured payment of the same party. Fails with a 409 for more
/// than the document takes or the payment has left.
pub async fn allocate(
    tenant_id: i64,
    branch_id: i64,
    payment_id: i64,
    document: Document,
    amount: &Decimal,
) -> laravel::Result<()> {
    money::check(amount, 2)?;
    let (paid, direction, customer_id, supplier_id) = db::query!(
        "SELECT amount, direction, customer_id, supplier_id FROM payments
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {payment_id} AND status = 'captured'
         FOR UPDATE"
    )
    .select_one_as::<(Decimal, Direction, Option<i64>, Option<i64>)>()
    .await?
    .or_abort(404)?;
    let used = db::query!(
        "SELECT COALESCE(SUM(amount), 0) FROM payment_allocations
         WHERE tenant_id = {tenant_id} AND payment_id = {payment_id}"
    )
    .scalar::<Decimal>()
    .await?
    .or_abort(500)?;
    if *amount <= money::zero() || used + amount > paid {
        laravel::abort!(409, "The payment doesn't have this much left.");
    }

    let (open, party) = open_amount(tenant_id, branch_id, document).await?;
    let payer = customer_id
        .map(Party::Customer)
        .or_else(|| supplier_id.map(Party::Supplier));
    let expected = match document {
        Document::Sale(_) => Direction::In,
        Document::SaleReturn(_) | Document::PurchaseInvoice(_) => Direction::Out,
    };
    if payer != party || direction != expected {
        laravel::abort!(409, "This payment belongs to someone else.");
    }
    if *amount > open {
        return Err(laravel::abort_with(
            409,
            format!("Only {} is open on this document.", open.round(2)),
        ));
    }

    let (sale_id, sale_return_id, purchase_invoice_id) = match document {
        Document::Sale(id) => (Some(id), None, None),
        Document::SaleReturn(id) => (None, Some(id), None),
        Document::PurchaseInvoice(id) => (None, None, Some(id)),
    };
    let now = laravel::now();
    db::query!(
        "INSERT INTO payment_allocations (tenant_id, payment_id, sale_id, sale_return_id, purchase_invoice_id, amount,
             created_at)
         VALUES ({tenant_id}, {payment_id}, {sale_id}, {sale_return_id}, {purchase_invoice_id}, {amount}, {now})"
    )
    .insert()
    .await?;

    Ok(())
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Payment {
    pub id: i64,
    pub direction: Direction,
    pub mode: Mode,
    pub amount: Decimal,
    pub tendered: Option<Decimal>,
    pub reference: Option<String>,
    pub created_at: Timestamp,
}

/// The payments and refunds of a sale, each with the part of it that is for the sale.
pub async fn of_sale(tenant_id: i64, sale_id: i64) -> laravel::Result<Vec<Payment>> {
    db::query!(
        "SELECT p.id, p.direction, p.mode, a.amount, p.tendered, p.reference, p.created_at
         FROM payment_allocations a
         JOIN payments p ON p.id = a.payment_id
         LEFT JOIN sale_returns r ON r.id = a.sale_return_id
         WHERE a.tenant_id = {tenant_id} AND (a.sale_id = {sale_id} OR r.sale_id = {sale_id}) ORDER BY a.id"
    )
    .select_as::<Payment>()
    .await
}
