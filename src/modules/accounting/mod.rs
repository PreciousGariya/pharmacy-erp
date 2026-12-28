//! The books. Design: docs/adr/004-money-and-journal.md
//!
//! [`post`] is the only writer. Each document calls it once, in its own transaction.
pub mod handlers;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::shared::money;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Account {
    Cash,
    /// The bank account, with UPI and card money on its way to it.
    Bank,
    /// What customers owe. An advance makes it negative.
    Receivable,
    Stock,
    /// Sent by one branch and not yet received by another.
    GoodsInTransit,
    GstInput,
    /// What the pharmacy owes suppliers.
    Payable,
    /// Received, but without the supplier's invoice.
    GoodsNotInvoiced,
    GstOutput,
    OpeningBalance,
    Sales,
    OtherIncome,
    CostOfGoods,
    /// Goods the hospital's wards used, at cost.
    WardConsumption,
    /// Gains and losses found in counts, corrections and transfers.
    StockDifferences,
    PurchaseDifferences,
    CashDifferences,
    Expenses,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl Account {
    pub fn kind(self) -> AccountKind {
        match self {
            Self::Cash | Self::Bank | Self::Receivable | Self::Stock | Self::GoodsInTransit | Self::GstInput => {
                AccountKind::Asset
            }
            Self::Payable | Self::GoodsNotInvoiced | Self::GstOutput => AccountKind::Liability,
            Self::OpeningBalance => AccountKind::Equity,
            Self::Sales | Self::OtherIncome => AccountKind::Income,
            Self::CostOfGoods
            | Self::WardConsumption
            | Self::StockDifferences
            | Self::PurchaseDifferences
            | Self::CashDifferences
            | Self::Expenses => AccountKind::Expense,
        }
    }

    /// Whether documents alone may post here, because something else must agree with the balance.
    pub fn is_controlled(self) -> bool {
        matches!(
            self,
            Self::Cash | Self::Receivable | Self::Payable | Self::Stock | Self::GoodsInTransit | Self::GoodsNotInvoiced
        )
    }
}

/// Whose ledger a line belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Party {
    Customer(i64),
    Supplier(i64),
}

impl Party {
    pub fn account(self) -> Account {
        match self {
            Self::Customer(_) => Account::Receivable,
            Self::Supplier(_) => Account::Payable,
        }
    }

    pub fn customer(self) -> Option<i64> {
        match self {
            Self::Customer(id) => Some(id),
            Self::Supplier(_) => None,
        }
    }

    pub fn supplier(self) -> Option<i64> {
        match self {
            Self::Supplier(id) => Some(id),
            Self::Customer(_) => None,
        }
    }
}

/// One line. A negative debit is a credit.
#[derive(Clone, Debug)]
pub struct Line {
    pub account: Account,
    pub debit: Decimal,
    pub party: Option<Party>,
}

pub fn debit(account: Account, amount: &Decimal) -> Line {
    Line {
        account,
        debit: amount.clone(),
        party: None,
    }
}

pub fn credit(account: Account, amount: &Decimal) -> Line {
    debit(account, &(money::zero() - amount))
}

impl Line {
    pub fn of(mut self, party: Option<Party>) -> Self {
        self.party = party;
        self
    }
}

/// What an entry records.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub tenant_id: i64,
    pub branch_id: i64,
    /// `None` when a payment provider caused it.
    pub posted_by: Option<i64>,
    pub date: Date,
    pub reference_type: &'static str,
    /// `None` for an entry made by hand.
    pub reference_id: Option<i64>,
    pub narration: &'a str,
}

/// Writes an entry, or nothing when every line is zero. Call it in the document's transaction.
pub async fn post(entry: Entry<'_>, lines: &[Line]) -> laravel::Result<Option<i64>> {
    let sum = lines.iter().fold(money::zero(), |sum, line| sum + &line.debit);
    if sum != money::zero() {
        return Err(laravel::Error::msg(format!(
            "the entry for {} {:?} is out of balance by {sum}",
            entry.reference_type, entry.reference_id
        )));
    }
    let lines: Vec<_> = lines.iter().filter(|line| line.debit != money::zero()).collect();
    if lines.is_empty() {
        return Ok(None);
    }

    let (tenant_id, now) = (entry.tenant_id, laravel::now());
    // Closing the books waits for this transaction, and this one for a closing in progress...
    let closed = db::query!("SELECT books_closed_through FROM tenants WHERE id = {tenant_id} FOR SHARE")
        .scalar::<Option<Date>>()
        .await?
        .flatten();
    if closed.is_some_and(|closed| entry.date <= closed) {
        laravel::abort!(409, "The books are closed for this day.");
    }

    let id = db::query!(
        "INSERT INTO journal_entries (tenant_id, branch_id, entry_date, reference_type, reference_id, narration,
             posted_by, created_at)
         VALUES ({tenant_id}, {entry.branch_id}, {entry.date}, {entry.reference_type}, {entry.reference_id},
             {entry.narration}, {entry.posted_by}, {now})"
    )
    .insert_returning_id()
    .await?
    .or_abort(500)?;
    for line in lines {
        let (debit, credit) = if line.debit > money::zero() {
            (line.debit.clone(), money::zero())
        } else {
            (money::zero(), money::zero() - &line.debit)
        };
        let (customer_id, supplier_id) = (
            line.party.and_then(Party::customer),
            line.party.and_then(Party::supplier),
        );
        db::query!(
            "INSERT INTO journal_lines (tenant_id, journal_entry_id, customer_id, supplier_id, account, debit, credit)
             VALUES ({tenant_id}, {id}, {customer_id}, {supplier_id}, {line.account}, {debit}, {credit})"
        )
        .insert()
        .await?;
    }

    Ok(Some(id))
}

/// What a customer owes, or what the pharmacy owes a supplier. Negative for an advance.
pub async fn balance(tenant_id: i64, party: Party) -> laravel::Result<Decimal> {
    let (customer_id, supplier_id) = (party.customer(), party.supplier());
    let debits = db::query!(
        "SELECT COALESCE(SUM(debit - credit), 0) FROM journal_lines
         WHERE tenant_id = {tenant_id} AND customer_id <=> {customer_id} AND supplier_id <=> {supplier_id}"
    )
    .scalar::<Decimal>()
    .await?
    .or_abort(500)?;

    Ok(match party {
        Party::Customer(_) => debits,
        Party::Supplier(_) => money::zero() - debits,
    })
}

/// Entries whose debits and credits differ. There should never be one.
pub async fn unbalanced(tenant_id: i64) -> laravel::Result<Vec<i64>> {
    db::query!(
        "SELECT journal_entry_id FROM journal_lines WHERE tenant_id = {tenant_id}
         GROUP BY journal_entry_id HAVING SUM(debit) <> SUM(credit)"
    )
    .select_as::<i64>()
    .await
}
