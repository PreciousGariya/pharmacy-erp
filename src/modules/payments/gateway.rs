//! Online payments through a provider. No real provider is connected yet (docs/adr/004-money-and-journal.md).
//!
//! A payment is pending until the provider's signed message says otherwise. Nothing the browser sends
//! can confirm one.
use laravel::axum::body::Bytes;
use laravel::axum::http::HeaderMap;
use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Direction, Document, Mode, PaymentStatus, allocate, book, open_amount};
use crate::config::gateway::Gateway;
use crate::modules::accounting::{Entry, Party};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, customers};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::money;
use crate::shared::signature::is_signed;

const SANDBOX: &str = "sandbox";
const CURRENCY: &str = "INR";

/// The secret that signs a provider's messages, or a 404 for a provider that isn't set up.
fn secret(provider: &str) -> laravel::Result<String> {
    let config = laravel::config();
    if provider != SANDBOX || config.app.env.is_production() {
        laravel::abort!(404);
    }

    config
        .section::<Gateway>()
        .sandbox_secret
        .clone()
        .filter(|secret| !secret.is_empty())
        .or_abort(404)
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewOnlinePayment {
    customer_id: i64,
    /// The sale it is for. An advance without one.
    sale_id: Option<i64>,
    amount: Decimal,
}

/// Asks for an online payment. It counts for nothing until [`webhook`] hears that it was captured.
///
/// A real provider is called after this transaction, never inside it.
pub async fn request(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewOnlinePayment>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PaymentsCollect)?);
    secret(SANDBOX)?;
    money::check(&input.amount, 2)?;
    if input.amount <= money::zero() {
        invalid!(amount => "Enter an amount above zero.");
    }

    let id = once(&tenancy, "online_payment", &key, &input, async {
        customers::lock_active(tenant_id, input.customer_id).await?;
        if let Some(sale_id) = input.sale_id {
            let (open, party) = open_amount(tenant_id, branch_id, Document::Sale(sale_id)).await?;
            if party != Some(Party::Customer(input.customer_id)) || input.amount > open {
                laravel::abort!(409, "This is more than the customer owes on the sale.");
            }
        }
        let (direction, mode, status, now) = (Direction::In, Mode::Online, PaymentStatus::Pending, laravel::now());
        let id = db::query!(
            "INSERT INTO payments (tenant_id, branch_id, direction, mode, status, amount, customer_id,
                 requested_sale_id, provider, created_by, created_at, updated_at)
             VALUES ({tenant_id}, {branch_id}, {direction}, {mode}, {status}, {input.amount}, {input.customer_id},
                 {input.sale_id}, {SANDBOX}, {tenancy.user_id}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        // The sandbox needs no call: it knows the payment by our own number...
        let reference = format!("{SANDBOX}-{id}");
        db::query!("UPDATE payments SET provider_reference = {reference} WHERE id = {id}")
            .update()
            .await?;
        audit::record(
            tenancy
                .event("payment.requested")
                .branch(branch_id)
                .target("payment", id)
                .details(json!({ "amount": input.amount, "provider": SANDBOX })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[derive(Deserialize)]
struct Message {
    event_id: String,
    reference: String,
    status: PaymentStatus,
    amount: Decimal,
    currency: String,
}

#[derive(db::FromRow)]
struct Requested {
    id: i64,
    tenant_id: i64,
    branch_id: i64,
    status: PaymentStatus,
    amount: Decimal,
    customer_id: Option<i64>,
    requested_sale_id: Option<i64>,
    timezone: String,
}

/// A provider's message about a payment. The signature over the exact bytes is the only proof.
pub async fn webhook(Params(provider): Params<String>, headers: HeaderMap, body: Bytes) -> laravel::Result<StatusCode> {
    let secret = secret(&provider)?;
    let signature = headers
        .get("x-signature")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    laravel::abort_unless(is_signed(&secret, &body, signature)?, 401)?;
    let Ok(message) = serde_json::from_slice::<Message>(&body) else {
        laravel::abort!(422, "This message can't be read.")
    };

    db::transaction(async |_| {
        let payment = db::query!(
            "SELECT p.id, p.tenant_id, p.branch_id, p.status, p.amount, p.customer_id, p.requested_sale_id, t.timezone
             FROM payments p JOIN tenants t ON t.id = p.tenant_id
             WHERE p.provider = {provider} AND p.provider_reference = {message.reference} FOR UPDATE OF p"
        )
        .select_one_as::<Requested>()
        .await?
        .or_abort(404)?;

        let matches = message.amount == payment.amount && message.currency == CURRENCY;
        let outcome = match (message.status, payment.status) {
            (PaymentStatus::Captured, PaymentStatus::Captured) => "repeated",
            (PaymentStatus::Captured, _) if !matches => "mismatch",
            (PaymentStatus::Captured, _) => "captured",
            (PaymentStatus::Failed, PaymentStatus::Pending) => "failed",
            // Money that arrived doesn't vanish by a late message, and pending says nothing new...
            _ => "ignored",
        };
        let now = laravel::now();
        let recorded = db::query!(
            "INSERT INTO payment_events (tenant_id, payment_id, provider, event_id, outcome, created_at)
             VALUES ({payment.tenant_id}, {payment.id}, {provider}, {message.event_id}, {outcome}, {now})"
        )
        .insert()
        .await;
        match recorded {
            // The provider sends a message again until it hears that we have it...
            Err(error) if db::is_unique_violation(&error) => return Ok(()),
            other => other?,
        };
        if outcome == "mismatch" {
            tracing::error!(
                payment_id = payment.id,
                "a provider reported another amount than was asked for"
            );
        }
        if !matches!(outcome, "captured" | "failed") {
            return Ok(());
        }

        db::query!("UPDATE payments SET status = {message.status}, updated_at = {now} WHERE id = {payment.id}")
            .update()
            .await?;
        if outcome == "captured" {
            capture(&payment).await?;
        }
        audit::record(
            audit::Event::new(
                if outcome == "captured" {
                    "payment.captured"
                } else {
                    "payment.failed"
                },
                Some(payment.tenant_id),
                None,
            )
            .branch(payment.branch_id)
            .target("payment", payment.id),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

async fn capture(payment: &Requested) -> laravel::Result<()> {
    let (tenant_id, branch_id) = (payment.tenant_id, payment.branch_id);
    let entry = Entry {
        tenant_id,
        branch_id,
        posted_by: None,
        date: laravel::now().in_tz(&payment.timezone)?.date(),
        reference_type: "payment",
        reference_id: Some(payment.id),
        narration: "Online payment received",
    };
    let party = payment.customer_id.map(Party::Customer);
    book(entry, Direction::In, Mode::Online, &payment.amount, party).await?;

    // Someone may have paid the sale in the meantime. What it doesn't take stays an advance...
    if let Some(sale_id) = payment.requested_sale_id {
        let (open, _) = open_amount(tenant_id, branch_id, Document::Sale(sale_id)).await?;
        let amount = open.min(payment.amount.clone());
        if amount > money::zero() {
            allocate(tenant_id, branch_id, payment.id, Document::Sale(sale_id), &amount).await?;
        }
    }

    Ok(())
}
