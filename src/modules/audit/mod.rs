//! Append-only audit trail. Nothing in the application updates or deletes an event.
pub mod handlers;

use laravel::context;
use laravel::http::{Next, middleware};
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

#[model]
pub struct AuditEvent {
    pub id: i64,
    #[serde(skip)]
    pub tenant_id: Option<i64>,
    pub branch_id: Option<i64>,
    pub actor_user_id: Option<i64>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub details: Value,
    pub request_id: Option<String>,
    pub ip_address: Option<String>,
    pub created_at: Timestamp,
}

/// An event to [`record`]. Keep passwords, tokens and patient data out of `details`.
#[must_use]
pub struct Event {
    tenant_id: Option<i64>,
    actor_user_id: Option<i64>,
    action: &'static str,
    target: Option<(&'static str, i64)>,
    branch_id: Option<i64>,
    details: Value,
}

impl Event {
    pub fn new(action: &'static str, tenant_id: Option<i64>, actor_user_id: Option<i64>) -> Self {
        Self {
            tenant_id,
            actor_user_id,
            action,
            target: None,
            branch_id: None,
            details: json!({}),
        }
    }

    pub fn target(mut self, kind: &'static str, id: i64) -> Self {
        self.target = Some((kind, id));
        self
    }

    pub fn branch(mut self, id: i64) -> Self {
        self.branch_id = Some(id);
        self
    }

    pub fn details(mut self, details: Value) -> Self {
        self.details = details;
        self
    }
}

/// Writes an event. Call it in the transaction of the change it describes, so both commit or neither.
pub async fn record(event: Event) -> laravel::Result<()> {
    create!(AuditEvent {
        tenant_id: event.tenant_id,
        branch_id: event.branch_id,
        actor_user_id: event.actor_user_id,
        action: event.action,
        target_type: event.target.map(|(kind, _)| kind.to_owned()),
        target_id: event.target.map(|(_, id)| id),
        details: event.details,
        request_id: context::get_hidden::<String>("request_id"),
        ip_address: context::get_hidden::<String>("ip_address"),
    })
    .await?;

    Ok(())
}

/// Remembers where a request came from, for the events it records.
#[middleware]
pub async fn capture_origin(request: Request, next: Next) -> Response {
    if let Some(id) = request.id() {
        context::add_hidden("request_id", id);
    }
    context::add_hidden("ip_address", request.ip().to_string());

    next.run(request).await
}
