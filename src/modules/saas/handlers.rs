use laravel::auth::Passwords;
use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Feature, PlatformAdmin};
use crate::modules::audit::{self, Event};
use crate::modules::rbac;
use crate::modules::tenants::{NewTenant, TenantMode, TenantStatus, provision};
use crate::modules::users::User;
use crate::shared::contains;

#[derive(Serialize, db::FromRow)]
struct PlanRow {
    id: i64,
    name: String,
    max_branches: Option<i32>,
    max_members: Option<i32>,
    features: Value,
    tenants: i64,
}

pub async fn plans(_: PlatformAdmin) -> laravel::Result<Json<Value>> {
    let rows = db::query!(
        "SELECT id, name, max_branches, max_members, features,
             (SELECT COUNT(*) FROM subscriptions s WHERE s.plan_id = plans.id) AS tenants
         FROM plans ORDER BY name"
    )
    .select_as::<PlanRow>()
    .await?;

    Ok(Json(json!({ "data": rows })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct PlanInput {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(min_value(1), max_value(10_000))]
    max_branches: Option<i32>,
    #[validate(min_value(1), max_value(100_000))]
    max_members: Option<i32>,
    #[validate(max_items(10))]
    features: Vec<Feature>,
}

pub async fn store_plan(
    admin: PlatformAdmin,
    Valid(input): Valid<PlanInput>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let id = db::transaction(async |_| {
        let (now, features) = (laravel::now(), json!(input.features));
        let inserted = db::query!(
            "INSERT INTO plans (name, max_branches, max_members, features, created_at, updated_at)
             VALUES ({input.name}, {input.max_branches}, {input.max_members}, {features}, {now}, {now})"
        )
        .insert_returning_id()
        .await;
        let id = unique_name(inserted)?.or_abort(500)?;
        audit::record(
            Event::new("plan.created", None, Some(admin.user_id))
                .target("plan", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

/// Changes a plan for every tenant that has it. What they already have stays.
pub async fn update_plan(
    admin: PlatformAdmin,
    Params(id): Params<i64>,
    Valid(input): Valid<PlanInput>,
) -> laravel::Result<StatusCode> {
    db::transaction(async |_| {
        db::query!("SELECT id FROM plans WHERE id = {id} FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        let (now, features) = (laravel::now(), json!(input.features));
        let updated = db::query!(
            "UPDATE plans SET name = {input.name}, max_branches = {input.max_branches}, max_members = {input.max_members},
                 features = {features}, updated_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await;
        unique_name(updated)?;
        audit::record(
            Event::new("plan.updated", None, Some(admin.user_id))
                .target("plan", id)
                .details(json!(input)),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

fn unique_name<T>(result: laravel::Result<T>) -> laravel::Result<T> {
    match result {
        Err(error) if db::is_unique_violation(&error) => invalid!(name => "Another plan has this name."),
        other => other,
    }
}

#[laravel::query]
pub struct Search {
    search: Option<String>,
    after: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct TenantRow {
    id: i64,
    name: String,
    slug: String,
    mode: TenantMode,
    status: TenantStatus,
    plan_id: Option<i64>,
    ends_on: Option<Date>,
    branches: i64,
    members: i64,
    /// In the last 30 days.
    sales: i64,
    online_orders: i64,
    created_at: Timestamp,
}

/// The tenants with how much they use, as counts only.
pub async fn tenants(_: PlatformAdmin, Query(query): Query<Search>) -> laravel::Result<Json<Value>> {
    let (like, after) = (
        contains(query.search.as_deref().unwrap_or("")),
        query.after.unwrap_or(0),
    );
    let since = laravel::now().minus(30.days());
    let mut rows = db::query!(
        "SELECT t.id, t.name, t.slug, t.mode, t.status, s.plan_id, s.ends_on,
             (SELECT COUNT(*) FROM branches b WHERE b.tenant_id = t.id AND b.status = 'active') AS branches,
             (SELECT COUNT(*) FROM tenant_memberships m
              WHERE m.tenant_id = t.id AND m.status = 'active' AND m.expires_at IS NULL) AS members,
             (SELECT COUNT(*) FROM sales x WHERE x.tenant_id = t.id AND x.created_at >= {since}) AS sales,
             (SELECT COUNT(*) FROM online_orders o WHERE o.tenant_id = t.id AND o.created_at >= {since}) AS online_orders,
             t.created_at
         FROM tenants t LEFT JOIN subscriptions s ON s.tenant_id = t.id
         WHERE t.id > {after} AND (t.name LIKE {like} OR t.slug LIKE {like}) ORDER BY t.id LIMIT 26"
    )
    .select_as::<TenantRow>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    Ok(Json(json!({ "data": rows, "next_after": next })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct TenantInput {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(regex(r"\A[a-z0-9-]{1,63}\z"))]
    slug: String,
    mode: TenantMode,
    #[validate(required, max_length(64))]
    timezone: String,
    #[transform(uppercase)]
    #[validate(required, max_length(20), alpha_dash)]
    branch_code: String,
    #[validate(required, max_length(255))]
    branch_name: String,
    #[validate(required, max_length(255))]
    admin_name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    admin_email: String,
    plan_id: i64,
}

/// Creates a tenant and emails its first administrator a link to set a password.
pub async fn store_tenant(
    admin: PlatformAdmin,
    passwords: Passwords<User>,
    Valid(input): Valid<TenantInput>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    if TimeZone::get(&input.timezone).is_err() {
        invalid!(timezone => "Choose a time zone such as Asia/Kolkata.");
    }
    let id = db::transaction(async |_| {
        lock_plan(input.plan_id).await?;
        let created = provision(NewTenant {
            name: &input.name,
            slug: &input.slug,
            mode: input.mode,
            timezone: &input.timezone,
            branch_code: &input.branch_code,
            branch_name: &input.branch_name,
            admin_name: &input.admin_name,
            admin_email: &input.admin_email,
            plan_id: Some(input.plan_id),
        })
        .await;
        let (tenant, _) = match created {
            Err(error) if db::is_unique_violation(&error) => invalid!(slug => "Another tenant has this short name."),
            other => other?,
        };
        record(
            &admin,
            "tenant.provisioned",
            tenant.id,
            json!({ "plan_id": input.plan_id }),
        )
        .await?;

        Ok(tenant.id)
    })
    .await?;

    // The tenant exists either way, and its administrator can ask for another link...
    if let Err(error) = passwords.send_reset_link(&input.admin_email).await {
        tracing::error!(%error, tenant.id = id, "The new administrator's password link wasn't sent");
    }

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

async fn lock_plan(id: i64) -> laravel::Result<()> {
    let found = db::query!("SELECT id FROM plans WHERE id = {id} FOR SHARE")
        .scalar::<i64>()
        .await?;
    if found.is_none() {
        invalid!(plan_id => "Choose a plan.");
    }

    Ok(())
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Standing {
    /// `suspended` blocks every sign-in to the tenant and keeps all data.
    status: TenantStatus,
    plan_id: i64,
    ends_on: Option<Date>,
}

pub async fn update_tenant(
    admin: PlatformAdmin,
    Params(id): Params<i64>,
    Valid(input): Valid<Standing>,
) -> laravel::Result<StatusCode> {
    db::transaction(async |_| {
        lock_plan(input.plan_id).await?;
        rbac::lock_tenant(id).await?;
        let now = laravel::now();
        db::query!("UPDATE tenants SET status = {input.status}, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
        db::query!(
            "INSERT INTO subscriptions (tenant_id, plan_id, ends_on, created_at, updated_at)
             VALUES ({id}, {input.plan_id}, {input.ends_on}, {now}, {now})
             ON DUPLICATE KEY UPDATE plan_id = {input.plan_id}, ends_on = {input.ends_on}, updated_at = {now}"
        )
        .statement()
        .await?;
        record(&admin, "tenant.standing_changed", id, json!(input)).await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Also in the tenant's own trail, so it sees what the service did.
async fn record(admin: &PlatformAdmin, action: &'static str, tenant_id: i64, details: Value) -> laravel::Result<()> {
    audit::record(
        Event::new(action, Some(tenant_id), Some(admin.user_id))
            .target("tenant", tenant_id)
            .details(details),
    )
    .await
}
