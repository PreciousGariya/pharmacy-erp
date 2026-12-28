use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Account, Entry, Line, Party, balance, post};
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::money;

#[laravel::query]
pub struct Page {
    /// Show records before this ID.
    pub before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct LedgerRow {
    id: i64,
    entry_date: Date,
    branch: String,
    narration: String,
    debit: Decimal,
    credit: Decimal,
}

/// The balance of `name` and the lines that make it up, newest first.
pub async fn ledger(tenant_id: i64, party: Party, name: &str, before: Option<i64>) -> laravel::Result<Json<Value>> {
    let (customer_id, supplier_id) = (party.customer(), party.supplier());
    let before = before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT l.id, e.entry_date, b.name AS branch, e.narration, l.debit, l.credit
         FROM journal_lines l
         JOIN journal_entries e ON e.id = l.journal_entry_id
         JOIN branches b ON b.id = e.branch_id
         WHERE l.tenant_id = {tenant_id} AND l.customer_id <=> {customer_id} AND l.supplier_id <=> {supplier_id}
           AND l.id < {before}
         ORDER BY l.id DESC LIMIT 51"
    )
    .select_as::<LedgerRow>()
    .await?;
    let more = rows.len() > 50;
    rows.truncate(50);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({
        "data": rows, "name": name, "balance": balance(tenant_id, party).await?, "next_before": next,
    })))
}

#[laravel::query]
pub struct Period {
    from: Date,
    to: Date,
}

/// Every account's movement in a period and its balance at the end, for the selected branch.
pub async fn trial_balance(tenancy: Tenancy, Query(period): Query<Period>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsApprove)?);
    let rows = db::query!(
        "SELECT l.account,
             COALESCE(SUM(IF(e.entry_date >= {period.from}, l.debit, 0)), 0),
             COALESCE(SUM(IF(e.entry_date >= {period.from}, l.credit, 0)), 0),
             SUM(l.debit - l.credit)
         FROM journal_lines l
         JOIN journal_entries e ON e.id = l.journal_entry_id
         WHERE l.tenant_id = {tenant_id} AND e.branch_id = {branch_id} AND e.entry_date <= {period.to}
         GROUP BY l.account"
    )
    .select_as::<(Account, Decimal, Decimal, Decimal)>()
    .await?;
    let accounts: Vec<_> = Account::VARIANTS
        .iter()
        .filter_map(|account| rows.iter().find(|(found, ..)| found == account))
        .map(|(account, debit, credit, balance)| {
            json!({
                "account": account, "kind": account.kind(), "debit": debit, "credit": credit, "balance": balance,
            })
        })
        .collect();
    let closed = db::query!("SELECT books_closed_through FROM tenants WHERE id = {tenant_id}")
        .scalar::<Option<Date>>()
        .await?
        .flatten();

    Ok(Json(json!({
        "data": accounts, "closed_through": closed, "unbalanced": super::unbalanced(tenant_id).await?,
    })))
}

#[derive(Serialize, db::FromRow)]
struct EntryRow {
    id: i64,
    entry_date: Date,
    reference_type: String,
    reference_id: Option<i64>,
    narration: String,
    posted_by: Option<String>,
    reversed: bool,
}

#[derive(Serialize, db::FromRow)]
struct LineRow {
    #[serde(skip)]
    journal_entry_id: i64,
    account: Account,
    party: Option<String>,
    debit: Decimal,
    credit: Decimal,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsApprove)?);
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT e.id, e.entry_date, e.reference_type, e.reference_id, e.narration, u.name AS posted_by,
             EXISTS (SELECT 1 FROM journal_entries r WHERE r.tenant_id = e.tenant_id
                     AND r.reference_type = 'reversal' AND r.reference_id = e.id) AS reversed
         FROM journal_entries e
         LEFT JOIN users u ON u.id = e.posted_by
         WHERE e.tenant_id = {tenant_id} AND e.branch_id = {branch_id} AND e.id < {before}
         ORDER BY e.id DESC LIMIT 26"
    )
    .select_as::<EntryRow>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    let lines = if ids.is_empty() {
        Vec::new()
    } else {
        db::query!(
            "SELECT l.journal_entry_id, l.account, COALESCE(c.name, s.name) AS party, l.debit, l.credit
             FROM journal_lines l
             LEFT JOIN customers c ON c.id = l.customer_id
             LEFT JOIN suppliers s ON s.id = l.supplier_id
             WHERE l.tenant_id = {tenant_id} AND l.journal_entry_id IN ({...ids}) ORDER BY l.id"
        )
        .select_as::<LineRow>()
        .await?
    };
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["lines"] = json!(
                lines
                    .iter()
                    .filter(|line| line.journal_entry_id == row.id)
                    .collect::<Vec<_>>()
            );
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}

#[laravel::input]
#[derive(Serialize)]
pub struct LineInput {
    account: Account,
    /// Below zero for a credit.
    debit: Decimal,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewEntry {
    date: Date,
    #[validate(required, max_length(500))]
    narration: String,
    #[validate(min_items(2), max_items(20))]
    lines: Vec<LineInput>,
}

/// An entry by hand, such as rent or capital. Accounts that documents keep are out of its reach.
pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewEntry>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsApprove)?);
    if input.date > tenancy.today()? {
        invalid!(date => "The date is in the future.");
    }
    let mut sum = money::zero();
    for line in &input.lines {
        money::check(&line.debit.abs(), 2)?;
        if line.account.is_controlled() {
            invalid!(lines => "Cash, stock and what others owe change only through their documents.");
        }
        sum += &line.debit;
    }
    if sum != money::zero() || input.lines.iter().any(|line| line.debit == money::zero()) {
        invalid!(lines => "The debits and credits must be equal, and no line zero.");
    }

    let id = once(&tenancy, "journal_entry", &key, &input, async {
        let lines: Vec<_> = input
            .lines
            .iter()
            .map(|line| super::debit(line.account, &line.debit))
            .collect();
        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: input.date,
            reference_type: "manual",
            reference_id: None,
            narration: &input.narration,
        };
        let id = post(entry, &lines).await?.or_abort(500)?;
        audit::record(
            tenancy
                .event("journal_entry.posted")
                .branch(branch_id)
                .target("journal_entry", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

/// Takes back an entry made by hand, with today's date.
pub async fn reverse(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsApprove)?);
    let today = tenancy.today()?;

    let reversal = db::transaction(async |_| {
        // No lock: entries never change, and a unique key stops a second reversal...
        let narration = db::query!(
            "SELECT narration FROM journal_entries
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} AND reference_type = 'manual'"
        )
        .scalar::<String>()
        .await?
        .or_abort(404)?;
        let lines: Vec<_> = db::query!(
            "SELECT account, credit - debit FROM journal_lines
             WHERE tenant_id = {tenant_id} AND journal_entry_id = {id} ORDER BY id"
        )
        .select_as::<(Account, Decimal)>()
        .await?
        .into_iter()
        .map(|(account, debit)| Line {
            account,
            debit,
            party: None,
        })
        .collect();
        let narration: String = format!("Reversal: {narration}").chars().take(500).collect();
        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: today,
            reference_type: "reversal",
            reference_id: Some(id),
            narration: &narration,
        };
        let reversal = match post(entry, &lines).await {
            Err(error) if db::is_unique_violation(&error) => {
                laravel::abort!(409, "This entry was already reversed.")
            }
            other => other?.or_abort(500)?,
        };
        audit::record(
            tenancy
                .event("journal_entry.reversed")
                .branch(branch_id)
                .target("journal_entry", id),
        )
        .await?;

        Ok(reversal)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": reversal } }))))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Closing {
    /// Nothing may be posted on or before this day. An earlier day, or none, opens the books again.
    through: Option<Date>,
    #[validate(required, max_length(500))]
    reason: String,
}

/// Closes or reopens the books of the whole organization.
pub async fn close(tenancy: Tenancy, Valid(input): Valid<Closing>) -> laravel::Result<StatusCode> {
    tenancy.require(Permission::PaymentsApprove)?;
    let tenant_id = tenancy.tenant_id;
    if input
        .through
        .is_some_and(|date| tenancy.today().is_ok_and(|today| date >= today))
    {
        invalid!(through => "Today isn't over yet.");
    }

    db::transaction(async |_| {
        let before = db::query!("SELECT books_closed_through FROM tenants WHERE id = {tenant_id} FOR UPDATE")
            .scalar::<Option<Date>>()
            .await?
            .flatten();
        db::query!("UPDATE tenants SET books_closed_through = {input.through} WHERE id = {tenant_id}")
            .update()
            .await?;
        audit::record(
            tenancy
                .event("books.closed_through")
                .target("tenant", tenant_id)
                .details(json!({ "before": before, "after": input.through, "reason": input.reason })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
