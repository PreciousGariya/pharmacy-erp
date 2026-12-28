//! Customers with an account. A walk-in needs none: a sale can carry just a name.
pub mod handlers;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CustomerStatus {
    Active,
    Inactive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CustomerKind {
    Retail,
    /// Buys whole packs at wholesale prices, to sell or use them under their own licence.
    Wholesale,
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub gstin: Option<String>,
    pub address: Option<String>,
    pub credit_limit: Decimal,
    pub kind: CustomerKind,
    pub drug_licence: Option<String>,
    pub licence_valid_until: Option<Date>,
    /// Days until what isn't paid at the counter is due.
    pub credit_days: i32,
    pub status: CustomerStatus,
}

pub async fn find(tenant_id: i64, id: i64) -> laravel::Result<Customer> {
    db::query!("SELECT * FROM customers WHERE tenant_id = {tenant_id} AND id = {id}")
        .select_one_as::<Customer>()
        .await?
        .map_or_else(|| invalid!(customer_id => "Choose an active customer."), Ok)
}

/// An active customer, or a 422 on `customer_id`. Locks it, so that sales on credit and payments of
/// one customer follow each other.
pub async fn lock_active(tenant_id: i64, id: i64) -> laravel::Result<Customer> {
    let customer = db::query!("SELECT * FROM customers WHERE tenant_id = {tenant_id} AND id = {id} FOR UPDATE")
        .select_one_as::<Customer>()
        .await?;

    match customer {
        Some(customer) if customer.status == CustomerStatus::Active => Ok(customer),
        _ => invalid!(customer_id => "Choose an active customer."),
    }
}
