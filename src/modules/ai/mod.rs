//! The assistant: reads documents into forms and finds reports. Design: docs/adr/009-assistant-and-forecasts.md
//!
//! It proposes and never saves. Nothing here may write stock, money, prescriptions or approvals.
pub mod documents;
mod evaluate;
mod matching;
pub mod questions;

use laravel::ai::{Agent, InvalidOutput, Overloaded, PendingPrompt, ProviderError, RateLimited};
use laravel::db;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::assistant::Assistant;
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    Invoices,
    Prescriptions,
    Questions,
}

#[laravel::input]
#[derive(Clone, Copy, Default, Serialize, db::FromRow)]
#[validate(authenticated)]
pub struct Settings {
    invoices: bool,
    prescriptions: bool,
    questions: bool,
}

/// The provider the operator named. A key alone turns nothing on.
fn provider() -> Option<String> {
    laravel::config()
        .section::<Assistant>()
        .provider
        .clone()
        .filter(|name| !name.is_empty())
}

async fn settings(tenant_id: i64) -> laravel::Result<Settings> {
    let settings =
        db::query!("SELECT invoices, prescriptions, questions FROM assistant_settings WHERE tenant_id = {tenant_id}")
            .select_one_as::<Settings>()
            .await?;

    Ok(settings.unwrap_or_default())
}

pub async fn show(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let settings = settings(tenancy.tenant_id).await?;

    Ok(Json(
        json!({ "data": { "provider": provider(), "settings": settings } }),
    ))
}

pub async fn update(tenancy: Tenancy, Valid(input): Valid<Settings>) -> laravel::Result<StatusCode> {
    tenancy.require(Permission::IntegrationManage)?;
    let (tenant_id, now) = (tenancy.tenant_id, laravel::now());
    if provider().is_none() && (input.invoices || input.prescriptions || input.questions) {
        laravel::abort!(409, "This server has no assistant. Its operator must set one up first.");
    }

    db::transaction(async |_| {
        db::query!(
            "INSERT INTO assistant_settings (tenant_id, invoices, prescriptions, questions, created_at, updated_at)
             VALUES ({tenant_id}, {input.invoices}, {input.prescriptions}, {input.questions}, {now}, {now})
             ON DUPLICATE KEY UPDATE invoices = {input.invoices}, prescriptions = {input.prescriptions},
                 questions = {input.questions}, updated_at = {now}"
        )
        .statement()
        .await?;
        audit::record(tenancy.event("assistant.changed").details(json!(input))).await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Fails unless the operator and the tenant both turned the job on. Then puts the sending on record,
/// before it happens and without the content.
async fn begin(tenancy: &Tenancy, job: Job, details: Value) -> laravel::Result<()> {
    let settings = settings(tenancy.tenant_id).await?;
    let on = match job {
        Job::Invoices => settings.invoices,
        Job::Prescriptions => settings.prescriptions,
        Job::Questions => settings.questions,
    };
    let Some(provider) = provider().filter(|_| on) else {
        laravel::abort!(409, "The assistant is off for this. An administrator can turn it on.");
    };
    let mut event = tenancy
        .event("assistant.sent")
        .details(json!({ "job": job, "provider": provider, "sent": details }));
    if let Some(branch_id) = tenancy.branch() {
        event = event.branch(branch_id);
    }

    audit::record(event).await
}

/// Waits for the answer. Never call it in a transaction. The framework's error can hold what the model
/// wrote, which may be patient data, so only the kind of error goes any further.
async fn answer<A: Agent>(prompt: PendingPrompt<A>) -> laravel::Result<A::Output> {
    let error = match prompt.await {
        Ok(response) => return Ok(response.output),
        Err(error) => error,
    };
    let (kind, status) = if error.is::<InvalidOutput>() {
        ("unusable answer", None)
    } else if error.is::<RateLimited>() || error.is::<Overloaded>() {
        ("busy", None)
    } else if let Some(error) = error.downcast_ref::<ProviderError>() {
        ("provider error", error.status)
    } else {
        ("no connection or time ran out", None)
    };
    tracing::warn!(kind, status, "the assistant didn't answer");

    laravel::abort!(
        503,
        "The assistant didn't answer. Fill in the form yourself, or try again later."
    )
}
