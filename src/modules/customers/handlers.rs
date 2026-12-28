use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::{Value, json};

use super::{Customer, CustomerKind, CustomerStatus};
use crate::modules::accounting::{self, Party};
use crate::modules::audit;
use crate::modules::rbac::Permission;
use crate::modules::saas::{self, Feature};
use crate::modules::sales::handlers::VIEWERS;
use crate::modules::tenants::Tenancy;
use crate::shared::{contains, money};

/// The credit limit, kind, drug licence, its last day, and the credit days.
type Terms = (Decimal, CustomerKind, Option<String>, Option<Date>, i32);

const PER_PAGE: i64 = 50;

#[laravel::query]
pub struct Search {
    search: Option<String>,
    /// Only this customer.
    id: Option<i64>,
    offset: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(query): Query<Search>) -> laravel::Result<Json<Value>> {
    tenancy.here_any(VIEWERS)?;
    let tenant_id = tenancy.tenant_id;
    let like = contains(query.search.as_deref().unwrap_or(""));
    let (offset, limit) = (query.offset.unwrap_or(0).max(0), PER_PAGE + 1);
    let mut customers = db::query!(
        "SELECT * FROM customers
         WHERE tenant_id = {tenant_id} AND (name LIKE {like} OR phone LIKE {like}) AND ({query.id} IS NULL OR id = {query.id})
         ORDER BY name, id LIMIT {limit} OFFSET {offset}"
    )
    .select_as::<Customer>()
    .await?;
    let next = (customers.len() as i64 == limit).then_some(offset + PER_PAGE);
    customers.truncate(PER_PAGE as usize);

    let ids: Vec<_> = customers.iter().map(|customer| customer.id).collect();
    let balances = if ids.is_empty() {
        Vec::new()
    } else {
        db::query!(
            "SELECT customer_id, SUM(debit - credit) FROM journal_lines
             WHERE tenant_id = {tenant_id} AND customer_id IN ({...ids}) GROUP BY customer_id"
        )
        .select_as::<(i64, Decimal)>()
        .await?
    };
    let data: Vec<_> = customers
        .iter()
        .map(|customer| {
            let owed = balances.iter().find(|(id, _)| *id == customer.id);
            let mut value = json!(customer);
            value["balance"] = json!(owed.map_or_else(money::zero, |(_, balance)| balance.clone()));
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_offset": next })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct CustomerInput {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(max_length(30))]
    phone: Option<String>,
    #[validate(email, max_length(255))]
    email: Option<String>,
    /// Only its shape is checked, not whether the number exists.
    #[transform(uppercase)]
    #[validate(regex(r"\A[0-9]{2}[A-Z0-9]{13}\z"))]
    gstin: Option<String>,
    #[validate(max_length(500))]
    address: Option<String>,
    credit_limit: Decimal,
    #[serde(default = "retail")]
    kind: CustomerKind,
    #[validate(max_length(100))]
    drug_licence: Option<String>,
    licence_valid_until: Option<Date>,
    #[serde(default)]
    #[validate(min_value(0), max_value(365))]
    credit_days: i32,
    status: CustomerStatus,
}

fn retail() -> CustomerKind {
    CustomerKind::Retail
}

/// Anyone who sells may add a customer. Only an approver of payments may give credit or wholesale prices.
async fn check(tenancy: &Tenancy, input: &CustomerInput, before: &Terms) -> laravel::Result<()> {
    money::check(&input.credit_limit, 2)?;
    let after = (
        input.credit_limit.clone(),
        input.kind,
        input.drug_licence.clone(),
        input.licence_valid_until,
        input.credit_days,
    );
    if after != *before {
        tenancy.here(Permission::PaymentsApprove)?;
    }
    if input.kind == CustomerKind::Wholesale && before.1 != CustomerKind::Wholesale {
        saas::require(tenancy.tenant_id, Feature::Wholesale).await?;
    }

    Ok(())
}

pub async fn store(tenancy: Tenancy, Valid(input): Valid<CustomerInput>) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.here_any(&[Permission::SalesCreate, Permission::PaymentsApprove])?;
    check(&tenancy, &input, &(money::zero(), CustomerKind::Retail, None, None, 0)).await?;
    let (tenant_id, now) = (tenancy.tenant_id, laravel::now());

    let id = db::transaction(async |_| {
        let id = db::query!(
            "INSERT INTO customers (tenant_id, name, phone, email, gstin, address, credit_limit, kind, drug_licence,
                 licence_valid_until, credit_days, status, created_at, updated_at)
             VALUES ({tenant_id}, {input.name}, {input.phone}, {input.email}, {input.gstin}, {input.address},
                 {input.credit_limit}, {input.kind}, {input.drug_licence}, {input.licence_valid_until},
                 {input.credit_days}, {input.status}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        audit::record(
            tenancy
                .event("customer.created")
                .target("customer", id)
                .details(json!({ "credit_limit": input.credit_limit, "kind": input.kind })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<CustomerInput>,
) -> laravel::Result<StatusCode> {
    tenancy.here_any(&[Permission::SalesCreate, Permission::PaymentsApprove])?;
    let (tenant_id, now) = (tenancy.tenant_id, laravel::now());

    db::transaction(async |_| {
        let before = db::query!(
            "SELECT credit_limit, kind, drug_licence, licence_valid_until, credit_days FROM customers
             WHERE tenant_id = {tenant_id} AND id = {id} FOR UPDATE"
        )
        .select_one_as::<Terms>()
        .await?
        .or_abort(404)?;
        check(&tenancy, &input, &before).await?;
        db::query!(
            "UPDATE customers
             SET name = {input.name}, phone = {input.phone}, email = {input.email}, gstin = {input.gstin},
                 address = {input.address}, credit_limit = {input.credit_limit}, kind = {input.kind},
                 drug_licence = {input.drug_licence}, licence_valid_until = {input.licence_valid_until},
                 credit_days = {input.credit_days}, status = {input.status},
                 updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(tenancy.event("customer.updated").target("customer", id).details(json!({
            "credit_limit": { "before": before.0, "after": input.credit_limit }, "kind": input.kind, "status": input.status,
        })))
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn ledger(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Query(page): Query<accounting::handlers::Page>,
) -> laravel::Result<Json<Value>> {
    tenancy.here_any(&[Permission::PaymentsCollect, Permission::PaymentsApprove])?;
    let tenant_id = tenancy.tenant_id;
    let name = db::query!("SELECT name FROM customers WHERE tenant_id = {tenant_id} AND id = {id}")
        .scalar::<String>()
        .await?
        .or_abort(404)?;

    accounting::handlers::ledger(tenant_id, Party::Customer(id), &name, page.before).await
}
