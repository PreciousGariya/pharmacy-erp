use laravel::prelude::*;
use serde_json::{Value, json};

use super::AuditEvent;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;

const PER_PAGE: u64 = 50;

#[laravel::query]
pub struct Page {
    /// Show events older than this one.
    before: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    tenancy.require(Permission::AuditView)?;

    let mut events = AuditEvent::query()
        .filter(AuditEvent::tenant_id.eq(tenancy.tenant_id))
        .order_by(AuditEvent::id.desc())
        .limit(PER_PAGE + 1);
    if let Some(before) = page.before {
        events = events.filter(AuditEvent::id.lt(before));
    }

    let mut events = events.get().await?;
    let more = events.len() as u64 > PER_PAGE;
    events.truncate(PER_PAGE as usize);
    let next = events.last().filter(|_| more).map(|event| event.id);

    Ok(Json(json!({ "data": events, "next_before": next })))
}
