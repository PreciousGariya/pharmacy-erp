use laravel::db;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Supplier, SupplierStatus, find};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{accounting, audit};
use crate::shared::contains;

const PER_PAGE: i64 = 50;

/// Anyone who buys, receives or pays needs the list.
pub const VIEWERS: &[Permission] = &[
    Permission::PurchaseCreate,
    Permission::PurchaseApprove,
    Permission::PurchasePost,
    Permission::PaymentsApprove,
];

#[laravel::query]
pub struct Search {
    search: Option<String>,
    offset: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(query): Query<Search>) -> laravel::Result<Json<Value>> {
    tenancy.here_any(VIEWERS)?;
    let like = contains(query.search.as_deref().unwrap_or(""));
    let (tenant_id, offset, limit) = (tenancy.tenant_id, query.offset.unwrap_or(0).max(0), PER_PAGE + 1);
    let mut suppliers = db::query!(
        "SELECT * FROM suppliers WHERE tenant_id = {tenant_id} AND (name LIKE {like} OR gstin LIKE {like})
         ORDER BY name LIMIT {limit} OFFSET {offset}"
    )
    .select_as::<Supplier>()
    .await?;
    let next = (suppliers.len() as i64 == limit).then_some(offset + PER_PAGE);
    suppliers.truncate(PER_PAGE as usize);

    Ok(Json(json!({ "data": suppliers, "next_offset": next })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct SupplierInput {
    #[validate(required, max_length(255))]
    name: String,
    /// Only its shape is checked, not whether the number exists.
    #[transform(uppercase)]
    #[validate(regex(r"\A[0-9]{2}[A-Z0-9]{13}\z"))]
    gstin: Option<String>,
    #[validate(max_length(100))]
    drug_licence: Option<String>,
    #[validate(max_length(30))]
    phone: Option<String>,
    #[validate(email, max_length(255))]
    email: Option<String>,
    #[validate(max_length(500))]
    address: Option<String>,
    #[validate(min_value(0), max_value(365))]
    credit_days: i32,
    status: SupplierStatus,
}

pub async fn store(tenancy: Tenancy, Valid(input): Valid<SupplierInput>) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.here(Permission::PurchaseCreate)?;
    let (tenant_id, now) = (tenancy.tenant_id, laravel::now());

    let id = db::transaction(async |_| {
        let id = duplicate_name(
            db::query!(
                "INSERT INTO suppliers (tenant_id, name, gstin, drug_licence, phone, email, address, credit_days,
                     status, created_at, updated_at)
                 VALUES ({tenant_id}, {input.name}, {input.gstin}, {input.drug_licence}, {input.phone}, {input.email},
                     {input.address}, {input.credit_days}, {input.status}, {now}, {now})"
            )
            .insert_returning_id()
            .await,
        )?
        .or_abort(500)?;
        audit::record(
            tenancy
                .event("supplier.created")
                .target("supplier", id)
                .details(json!(input)),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": find(tenant_id, id).await? }))))
}

pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<SupplierInput>,
) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::PurchaseCreate)?;
    let (tenant_id, now) = (tenancy.tenant_id, laravel::now());

    db::transaction(async |_| {
        let before = find(tenant_id, id).await?.or_abort(404)?;
        duplicate_name(
            db::query!(
                "UPDATE suppliers SET name = {input.name}, gstin = {input.gstin}, drug_licence = {input.drug_licence},
                     phone = {input.phone}, email = {input.email}, address = {input.address},
                     credit_days = {input.credit_days}, status = {input.status}, updated_at = {now}
                 WHERE tenant_id = {tenant_id} AND id = {id}"
            )
            .update()
            .await,
        )?;
        audit::record(
            tenancy
                .event("supplier.updated")
                .target("supplier", id)
                .details(json!({ "before": before, "after": input })),
        )
        .await
    })
    .await?;

    Ok(Json(json!({ "data": find(tenant_id, id).await? })))
}

fn duplicate_name<T>(result: laravel::Result<T>) -> laravel::Result<T> {
    match result {
        Err(error) if db::is_unique_violation(&error) => invalid!(name => "A supplier with this name already exists."),
        other => other,
    }
}

pub async fn ledger(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Query(page): Query<accounting::handlers::Page>,
) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::PaymentsApprove)?;
    let tenant_id = tenancy.tenant_id;
    let supplier = find(tenant_id, id).await?.or_abort(404)?;

    accounting::handlers::ledger(tenant_id, accounting::Party::Supplier(id), &supplier.name, page.before).await
}
