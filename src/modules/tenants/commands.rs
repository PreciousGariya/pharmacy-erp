use laravel::console::{Console, command};
use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use super::{NewTenant, Tenant, TenantMode, TenantStatus, provision};
use crate::modules::audit;

/// Create a tenant with its first branch and an administrator.
#[command("tenant:create")]
#[allow(clippy::too_many_arguments)]
async fn create_tenant(
    /// Short unique name in lowercase letters, digits and hyphens.
    slug: String,
    /// The organization's name.
    name: String,
    /// The administrator's email address.
    #[arg(long)]
    admin_email: String,
    /// The administrator's name.
    #[arg(long)]
    admin_name: String,
    /// retail, hospital or wholesale.
    #[arg(long, default_value = "retail")]
    mode: String,
    #[arg(long, default_value = "Asia/Kolkata")] timezone: String,
    #[arg(long, default_value = "MAIN")] branch_code: String,
    #[arg(long, default_value = "Main branch")] branch_name: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let valid_slug = (1..=63).contains(&slug.len())
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if !valid_slug {
        laravel::abort!(422, "The slug may only hold lowercase letters, digits and hyphens.");
    }
    let mode: TenantMode = serde_json::from_value(json!(mode)).context("the mode is retail, hospital or wholesale")?;

    let (tenant, branch) = provision(NewTenant {
        name: &name,
        slug: &slug,
        mode,
        timezone: &timezone,
        branch_code: &branch_code,
        branch_name: &branch_name,
        admin_name: &admin_name,
        admin_email: &admin_email.trim().to_lowercase(),
        plan_id: None,
    })
    .await?;

    console.success(format!(
        "Tenant `{}` created with branch `{}`.",
        tenant.slug, branch.code
    ));
    console.info("A new administrator sets a password with \"Forgot password\" on the sign-in page.");

    Ok(())
}

/// Suspend a tenant or make it active again. Suspension blocks access and keeps all data.
#[command("tenant:status")]
async fn set_status(
    slug: String,
    /// active or suspended.
    status: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let status: TenantStatus = serde_json::from_value(json!(status)).context("the status is active or suspended")?;

    laravel::db::transaction(async |_| {
        let mut tenant = Tenant::query().filter(Tenant::slug.eq(&slug)).first_or_fail().await?;
        update!(tenant { status }).await?;
        audit::record(
            audit::Event::new("tenant.status_changed", Some(tenant.id), None)
                .target("tenant", tenant.id)
                .details(json!({ "status": status })),
        )
        .await
    })
    .await?;

    console.success(format!("Tenant `{slug}` updated."));

    Ok(())
}
