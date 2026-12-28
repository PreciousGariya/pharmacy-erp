//! Tenants and the tenant context of a request. Design: docs/adr/002-tenancy-and-authorization.md
mod commands;
pub mod company;
mod context;

use laravel::db;
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::json;

pub use context::{Tenancy, select};

use crate::modules::audit;
use crate::modules::branches::{self, Branch};
use crate::modules::rbac::{self, Assignment};
use crate::modules::saas;
use crate::modules::users;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TenantStatus {
    Active,
    Suspended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TenantMode {
    Retail,
    Hospital,
    Wholesale,
}

#[model]
pub struct Tenant {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub status: TenantStatus,
    pub mode: TenantMode,
    pub timezone: String,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

pub struct NewTenant<'a> {
    pub name: &'a str,
    pub slug: &'a str,
    pub mode: TenantMode,
    pub timezone: &'a str,
    pub branch_code: &'a str,
    pub branch_name: &'a str,
    pub admin_name: &'a str,
    pub admin_email: &'a str,
    /// Without one, the plan that has no limits.
    pub plan_id: Option<i64>,
}

/// Creates a tenant with its first branch, the starting roles and an administrator.
pub async fn provision(new: NewTenant<'_>) -> laravel::Result<(Tenant, Branch)> {
    TimeZone::get(new.timezone).with_context(|| format!("`{}` isn't a time zone", new.timezone))?;

    db::transaction(async |_| {
        let tenant = create!(Tenant {
            name: new.name,
            slug: new.slug,
            status: TenantStatus::Active,
            mode: new.mode,
            timezone: new.timezone,
        })
        .await?;
        saas::subscribe(tenant.id, new.plan_id).await?;
        let branch = branches::create(tenant.id, new.branch_code, new.branch_name, None).await?;

        let admin_role = rbac::create_default_roles(tenant.id).await?;
        let (user, _) = users::find_or_create(new.admin_name, new.admin_email).await?;
        let membership = users::add_member(tenant.id, &user, new.admin_name).await?;
        rbac::assign(
            tenant.id,
            membership.id,
            &[Assignment {
                role_id: admin_role,
                branch_id: None,
            }],
        )
        .await?;

        audit::record(
            audit::Event::new("tenant.created", Some(tenant.id), None)
                .target("tenant", tenant.id)
                .details(json!({ "slug": tenant.slug, "admin_membership_id": membership.id })),
        )
        .await?;

        Ok((tenant, branch))
    })
    .await
}
