use laravel::db;
use laravel::model::update;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde_json::{Value, json};

use super::{Branch, BranchStatus};
use crate::modules::rbac::{self, Permission};
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, saas};
use crate::shared::money;

/// Managers see every branch, and other members the active ones they work in.
pub async fn index(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let mut branches = Branch::query()
        .filter(Branch::tenant_id.eq(tenancy.tenant_id))
        .order_by(Branch::code);
    if !tenancy.can(Permission::BranchesManage) {
        branches = branches.filter(Branch::id.is_in(tenancy.branches()));
    }

    Ok(Json(json!({ "data": branches.get().await? })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewBranch {
    #[transform(uppercase)]
    #[validate(required, max_length(20), alpha_dash)]
    code: String,
    #[validate(required, max_length(255))]
    name: String,
    #[validate(max_length(500))]
    address: Option<String>,
}

pub async fn store(tenancy: Tenancy, Valid(input): Valid<NewBranch>) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.require(Permission::BranchesManage)?;

    let branch = db::transaction(async |_| {
        rbac::lock_tenant(tenancy.tenant_id).await?;
        let branch =
            duplicate_code(super::create(tenancy.tenant_id, &input.code, &input.name, input.address.as_deref()).await)?;
        saas::check_limits(tenancy.tenant_id).await?;
        audit::record(
            tenancy
                .event("branch.created")
                .branch(branch.id)
                .target("branch", branch.id)
                .details(json!({ "code": branch.code, "name": branch.name })),
        )
        .await?;

        Ok(branch)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": branch }))))
}

#[laravel::input(fills = Branch)]
#[validate(authenticated)]
pub struct EditBranch {
    #[validate(required, max_length(255))]
    name: Sometimes<String>,
    #[validate(max_length(500))]
    address: Sometimes<Option<String>>,
    #[validate(max_length(30))]
    phone: Sometimes<Option<String>>,
    /// Only its shape is checked, not whether the number exists.
    #[transform(uppercase)]
    #[validate(regex(r"\A[0-9]{2}[A-Z0-9]{13}\z"))]
    gstin: Sometimes<Option<String>>,
    #[validate(max_length(100))]
    drug_licence: Sometimes<Option<String>>,
    #[transform(uppercase)]
    #[validate(regex(r"\A[A-Z0-9]{1,4}\z"))]
    invoice_prefix: Sometimes<Option<String>>,
    discount_limit: Sometimes<Decimal>,
    status: Sometimes<BranchStatus>,
}

pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<EditBranch>,
) -> laravel::Result<Json<Value>> {
    tenancy.require(Permission::BranchesManage)?;
    if let Some(limit) = input.discount_limit.present() {
        money::check_percent(limit)?;
    }

    let branch = db::transaction(async |_| {
        rbac::lock_tenant(tenancy.tenant_id).await?;
        let mut branch = Branch::query()
            .filter(Branch::tenant_id.eq(tenancy.tenant_id) & Branch::id.eq(id))
            .lock_for_update()
            .first_or_fail()
            .await?;
        let (before, was_active) = (json!(branch), branch.status == BranchStatus::Active);
        match update!(branch { ..input }).await {
            Err(error) if db::is_unique_violation(&error) => {
                invalid!(invoice_prefix => "Another branch uses this prefix.")
            }
            other => other?,
        };
        if !was_active && branch.status == BranchStatus::Active {
            saas::check_limits(tenancy.tenant_id).await?;
        }
        audit::record(
            tenancy
                .event("branch.updated")
                .branch(id)
                .target("branch", id)
                .details(json!({ "before": before, "after": branch })),
        )
        .await?;

        Ok(branch)
    })
    .await?;

    Ok(Json(json!({ "data": branch })))
}

fn duplicate_code<T>(result: laravel::Result<T>) -> laravel::Result<T> {
    match result {
        Err(error) if db::is_unique_violation(&error) => invalid!(code => "A branch with this code already exists."),
        other => other,
    }
}
