//! A drawer in one person's care, from counting it out to counting it back.
use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::modules::accounting::{self, Account, Entry, credit, debit};
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::money;

/// Who may hold a drawer.
const HOLDERS: &[Permission] = &[
    Permission::PaymentsCollect,
    Permission::PaymentsRefund,
    Permission::PaymentsApprove,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ShiftStatus {
    Open,
    /// Counted with a difference that someone else must accept.
    Closed,
    Approved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CashKind {
    ToBank,
    FromBank,
    Expense,
}

/// The user's open shift, or a 409 without one. Locks it, so it can't close under a payment.
pub async fn current(tenant_id: i64, branch_id: i64, user_id: i64) -> laravel::Result<i64> {
    let id = db::query!(
        "SELECT id FROM cash_shifts
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND open_for = {user_id} FOR UPDATE"
    )
    .scalar::<i64>()
    .await?;

    match id {
        Some(id) => Ok(id),
        None => laravel::abort!(409, "Open your cash shift first."),
    }
}

/// What the drawer should hold now.
async fn expected(tenant_id: i64, id: i64) -> laravel::Result<Decimal> {
    db::query!(
        "SELECT s.opening_cash
             + COALESCE((SELECT SUM(IF(p.direction = 'in', p.amount, -p.amount)) FROM payments p
                         WHERE p.tenant_id = {tenant_id} AND p.cash_shift_id = s.id), 0)
             + COALESCE((SELECT SUM(IF(m.kind = 'from_bank', m.amount, -m.amount)) FROM cash_movements m
                         WHERE m.tenant_id = {tenant_id} AND m.cash_shift_id = s.id), 0)
         FROM cash_shifts s WHERE s.tenant_id = {tenant_id} AND s.id = {id}"
    )
    .scalar::<Decimal>()
    .await?
    .or_abort(404)
}

#[laravel::input]
#[validate(authenticated)]
pub struct Opening {
    opening_cash: Decimal,
}

pub async fn open(tenancy: Tenancy, Valid(input): Valid<Opening>) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(HOLDERS)?);
    money::check(&input.opening_cash, 2)?;

    let id = db::transaction(async |_| {
        let (status, now, user_id) = (ShiftStatus::Open, laravel::now(), tenancy.user_id);
        let opened = db::query!(
            "INSERT INTO cash_shifts (tenant_id, branch_id, user_id, open_for, status, opening_cash, opened_at)
             VALUES ({tenant_id}, {branch_id}, {user_id}, {user_id}, {status}, {input.opening_cash}, {now})"
        )
        .insert_returning_id()
        .await;
        let id = match opened {
            Err(error) if db::is_unique_violation(&error) => {
                laravel::abort!(409, "You already have an open shift here.")
            }
            other => other?.or_abort(500)?,
        };
        audit::record(
            tenancy
                .event("cash_shift.opened")
                .branch(branch_id)
                .target("cash_shift", id)
                .details(json!({ "opening_cash": input.opening_cash })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewMovement {
    kind: CashKind,
    amount: Decimal,
    #[validate(required, max_length(500))]
    reason: String,
}

/// Cash that enters or leaves the drawer for something other than a customer or supplier.
pub async fn store_movement(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewMovement>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(HOLDERS)?);
    money::check(&input.amount, 2)?;
    if input.amount <= money::zero() {
        invalid!(amount => "Enter an amount above zero.");
    }

    let id = once(&tenancy, "cash_movement", &key, &input, async {
        let shift_id = current(tenant_id, branch_id, tenancy.user_id).await?;
        if input.kind != CashKind::FromBank && expected(tenant_id, shift_id).await? < input.amount {
            laravel::abort!(409, "The drawer doesn't hold this much.");
        }
        let now = laravel::now();
        let id = db::query!(
            "INSERT INTO cash_movements (tenant_id, cash_shift_id, kind, amount, reason, created_by, created_at)
             VALUES ({tenant_id}, {shift_id}, {input.kind}, {input.amount}, {input.reason}, {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        let (to, from) = match input.kind {
            CashKind::ToBank => (Account::Bank, Account::Cash),
            CashKind::FromBank => (Account::Cash, Account::Bank),
            CashKind::Expense => (Account::Expenses, Account::Cash),
        };
        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: tenancy.today()?,
            reference_type: "cash_movement",
            reference_id: Some(id),
            narration: &input.reason,
        };
        accounting::post(entry, &[debit(to, &input.amount), credit(from, &input.amount)]).await?;
        audit::record(
            tenancy
                .event("cash_movement.posted")
                .branch(branch_id)
                .target("cash_movement", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Counting {
    counted_cash: Decimal,
    #[validate(max_length(500))]
    notes: Option<String>,
}

/// Counts the user's drawer. A difference goes to the books at once and waits for approval.
pub async fn close(tenancy: Tenancy, Valid(input): Valid<Counting>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(HOLDERS)?);
    money::check(&input.counted_cash, 2)?;

    let (id, expected, difference) = db::transaction(async |_| {
        let id = current(tenant_id, branch_id, tenancy.user_id).await?;
        let expected = expected(tenant_id, id).await?;
        let difference = &input.counted_cash - &expected;
        let status = if difference == money::zero() {
            ShiftStatus::Approved
        } else {
            ShiftStatus::Closed
        };
        if status == ShiftStatus::Closed && input.notes.is_none() {
            // The sum stays unsaid: a cashier who knows it can make the count fit...
            invalid!(notes => "The count doesn't match the shift. Count again, or explain the difference.");
        }
        let now = laravel::now();
        db::query!(
            "UPDATE cash_shifts
             SET open_for = NULL, status = {status}, expected_cash = {expected}, counted_cash = {input.counted_cash},
                 notes = {input.notes}, closed_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: tenancy.today()?,
            reference_type: "cash_shift",
            reference_id: Some(id),
            narration: "Cash difference at the end of a shift",
        };
        accounting::post(
            entry,
            &[
                debit(Account::Cash, &difference),
                credit(Account::CashDifferences, &difference),
            ],
        )
        .await?;
        audit::record(
            tenancy
                .event("cash_shift.closed")
                .branch(branch_id)
                .target("cash_shift", id)
                .details(json!({ "expected": expected, "counted": input.counted_cash })),
        )
        .await?;

        Ok((id, expected, difference))
    })
    .await?;

    Ok(Json(
        json!({ "data": { "id": id, "expected_cash": expected, "difference": difference } }),
    ))
}

/// Accepts the difference of someone else's shift.
pub async fn approve(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsApprove)?);

    db::transaction(async |_| {
        let (user_id, status) = db::query!(
            "SELECT user_id, status FROM cash_shifts
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
        )
        .select_one_as::<(i64, ShiftStatus)>()
        .await?
        .or_abort(404)?;
        if status != ShiftStatus::Closed {
            laravel::abort!(409, "This shift isn't waiting for approval.");
        }
        if user_id == tenancy.user_id {
            laravel::abort!(403, "Someone else must approve your shift.");
        }
        let (status, now) = (ShiftStatus::Approved, laravel::now());
        db::query!(
            "UPDATE cash_shifts SET status = {status}, approved_by = {tenancy.user_id}, approved_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event("cash_shift.approved")
                .branch(branch_id)
                .target("cash_shift", id),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    user_id: i64,
    user: String,
    status: ShiftStatus,
    opening_cash: Decimal,
    expected_cash: Option<Decimal>,
    counted_cash: Option<Decimal>,
    notes: Option<String>,
    opened_at: Timestamp,
    closed_at: Option<Timestamp>,
}

/// The branch's shifts for an approver, and otherwise the user's own.
pub async fn index(tenancy: Tenancy, Query(page): Query<accounting::handlers::Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(HOLDERS)?);
    let all = tenancy.can_in(Permission::PaymentsApprove, branch_id);
    let before = page.before.unwrap_or(i64::MAX);
    let mut rows = db::query!(
        "SELECT s.id, s.user_id, u.name AS user, s.status, s.opening_cash, s.expected_cash, s.counted_cash, s.notes,
             s.opened_at, s.closed_at
         FROM cash_shifts s
         JOIN users u ON u.id = s.user_id
         WHERE s.tenant_id = {tenant_id} AND s.branch_id = {branch_id} AND s.id < {before}
           AND ({all} OR s.user_id = {tenancy.user_id})
         ORDER BY s.id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({ "data": rows, "next_before": next })))
}
