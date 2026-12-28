//! Wholesale prices: per medicine, from a quantity on, with GST included (ADR-007).
use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, medicines};
use crate::shared::money;

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Price {
    #[serde(skip)]
    pub medicine_id: i64,
    /// Base units, as is `price_quantity`.
    pub min_quantity: i64,
    pub price: Decimal,
    pub price_quantity: i64,
}

/// The prices of these medicines, for the largest quantities first.
pub async fn prices(tenant_id: i64, medicine_ids: &[i64]) -> laravel::Result<Vec<Price>> {
    if medicine_ids.is_empty() {
        return Ok(Vec::new());
    }

    db::query!(
        "SELECT medicine_id, min_quantity, price, price_quantity FROM wholesale_prices
         WHERE tenant_id = {tenant_id} AND medicine_id IN ({...medicine_ids}) ORDER BY min_quantity DESC"
    )
    .select_as::<Price>()
    .await
}

pub async fn show(tenancy: Tenancy, Params(medicine_id): Params<i64>) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::MedicinesView)?;

    Ok(Json(
        json!({ "data": prices(tenancy.tenant_id, &[medicine_id]).await? }),
    ))
}

#[laravel::input]
#[derive(Serialize)]
pub struct PriceInput {
    #[validate(min_value(1), max_value(1_000_000_000))]
    min_quantity: i64,
    price: Decimal,
    #[validate(min_value(1), max_value(1_000_000))]
    price_quantity: i64,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Prices {
    #[validate(max_items(20))]
    prices: Vec<PriceInput>,
}

/// Replaces the wholesale prices of a medicine. Without any, it isn't sold wholesale.
pub async fn replace(
    tenancy: Tenancy,
    Params(medicine_id): Params<i64>,
    Valid(input): Valid<Prices>,
) -> laravel::Result<StatusCode> {
    tenancy.here(Permission::MedicinesUpdate)?;
    let tenant_id = tenancy.tenant_id;
    for price in &input.prices {
        money::check(&price.price, 4)?;
        if price.price <= money::zero() {
            invalid!(prices => "A price must be above zero.");
        }
    }

    db::transaction(async |_| {
        laravel::abort_unless(!medicines::find(tenant_id, &[medicine_id]).await?.is_empty(), 404)?;
        let before = prices(tenant_id, &[medicine_id]).await?;
        db::query!("DELETE FROM wholesale_prices WHERE tenant_id = {tenant_id} AND medicine_id = {medicine_id}")
            .delete()
            .await?;
        let now = laravel::now();
        for price in &input.prices {
            let inserted = db::query!(
                "INSERT INTO wholesale_prices (tenant_id, medicine_id, min_quantity, price, price_quantity, set_by,
                     created_at)
                 VALUES ({tenant_id}, {medicine_id}, {price.min_quantity}, {price.price}, {price.price_quantity},
                     {tenancy.user_id}, {now})"
            )
            .insert()
            .await;
            match inserted {
                Err(error) if db::is_unique_violation(&error) => {
                    invalid!(prices => "Enter one price for each quantity.")
                }
                other => other?,
            };
        }
        audit::record(
            tenancy
                .event("wholesale_prices.set")
                .target("medicine", medicine_id)
                .details(json!({ "before": before, "after": input.prices })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
