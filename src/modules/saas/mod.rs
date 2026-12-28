//! Plans of tenants, and the people who run the service. Design: docs/adr/008-saas-and-online-orders.md
mod commands;
pub mod handlers;

use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::modules::users::User;

/// What a plan lets a tenant start using. It never replaces a permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Hospital,
    Wholesale,
    OnlineOrders,
}

#[derive(Clone, Debug, db::FromRow)]
struct Terms {
    max_branches: Option<i32>,
    max_members: Option<i32>,
    features: Value,
    timezone: String,
    ends_on: Option<Date>,
}

/// The terms of the tenant's plan, or `None` once it has ended.
async fn terms(tenant_id: i64) -> laravel::Result<Option<Terms>> {
    let terms = db::query!(
        "SELECT p.max_branches, p.max_members, p.features, t.timezone, s.ends_on
         FROM subscriptions s
         JOIN plans p ON p.id = s.plan_id
         JOIN tenants t ON t.id = s.tenant_id
         WHERE s.tenant_id = {tenant_id}"
    )
    .select_one_as::<Terms>()
    .await?;
    let Some(terms) = terms else { return Ok(None) };
    let today = laravel::now().in_tz(&terms.timezone)?.date();

    Ok(terms.ends_on.is_none_or(|last| last >= today).then_some(terms))
}

pub async fn has(tenant_id: i64, feature: Feature) -> laravel::Result<bool> {
    let terms = terms(tenant_id).await?;

    Ok(terms.is_some_and(|terms| {
        terms
            .features
            .as_array()
            .is_some_and(|all| all.contains(&json!(feature)))
    }))
}

/// Fails with a 409 unless the tenant's plan has the feature.
pub async fn require(tenant_id: i64, feature: Feature) -> laravel::Result<()> {
    if !has(tenant_id, feature).await? {
        laravel::abort!(409, "Your plan doesn't include this, or it has ended.");
    }

    Ok(())
}

/// Fails with a 409 when the tenant already has more active branches or members than its plan allows.
/// Call it after adding one, in a transaction that began with `rbac::lock_tenant`.
pub async fn check_limits(tenant_id: i64) -> laravel::Result<()> {
    let Some(terms) = terms(tenant_id).await? else {
        laravel::abort!(409, "Your plan has ended, so nothing can be added.")
    };
    let (branches, members) = usage(tenant_id).await?;
    if terms.max_branches.is_some_and(|most| branches > i64::from(most)) {
        laravel::abort!(409, "Your plan doesn't allow another active branch.");
    }
    if terms.max_members.is_some_and(|most| members > i64::from(most)) {
        laravel::abort!(409, "Your plan doesn't allow another active member.");
    }

    Ok(())
}

/// Active branches and members. Someone whose access has an end isn't counted: support is no seat.
async fn usage(tenant_id: i64) -> laravel::Result<(i64, i64)> {
    db::query!(
        "SELECT (SELECT COUNT(*) FROM branches WHERE tenant_id = {tenant_id} AND status = 'active'),
             (SELECT COUNT(*) FROM tenant_memberships
              WHERE tenant_id = {tenant_id} AND status = 'active' AND expires_at IS NULL)"
    )
    .select_one_as::<(i64, i64)>()
    .await?
    .or_abort(500)
}

/// Gives a new tenant its plan. Without one it gets `Complete`, which has no limits.
pub async fn subscribe(tenant_id: i64, plan_id: Option<i64>) -> laravel::Result<()> {
    let now = laravel::now();
    let plan_id = match plan_id {
        Some(id) => id,
        None => {
            let features = json!(Feature::VARIANTS);
            db::query!(
                "INSERT IGNORE INTO plans (name, features, created_at, updated_at) VALUES ('Complete', {features}, {now}, {now})"
            )
            .statement()
            .await?;
            db::query!("SELECT id FROM plans WHERE name = 'Complete'")
                .scalar::<i64>()
                .await?
                .or_abort(500)?
        }
    };
    db::query!(
        "INSERT INTO subscriptions (tenant_id, plan_id, created_at, updated_at) VALUES ({tenant_id}, {plan_id}, {now}, {now})"
    )
    .insert()
    .await?;

    Ok(())
}

/// Someone who runs the service. It gives no access to any tenant's records.
pub struct PlatformAdmin {
    pub user_id: i64,
}

impl<S: Send + Sync> FromRequestParts<S> for PlatformAdmin {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> laravel::Result<Self> {
        let Authenticated(user) =
            <Authenticated<User> as FromRequestParts<S>>::from_request_parts(parts, state).await?;
        laravel::abort_unless(user.platform_admin, 403)?;
        if !user.has_two_factor() {
            laravel::abort!(403, "Turn on two-factor sign-in first.");
        }

        Ok(Self { user_id: user.id })
    }
}
