//! The companies medicines are bought from.
pub mod handlers;

use laravel::db;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SupplierStatus {
    Active,
    Inactive,
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub gstin: Option<String>,
    pub drug_licence: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub credit_days: i32,
    pub status: SupplierStatus,
}

pub async fn find(tenant_id: i64, id: i64) -> laravel::Result<Option<Supplier>> {
    db::query!("SELECT * FROM suppliers WHERE tenant_id = {tenant_id} AND id = {id}")
        .select_one_as::<Supplier>()
        .await
}

/// An active supplier, or a 422 on `supplier_id`.
pub async fn active(tenant_id: i64, id: i64) -> laravel::Result<Supplier> {
    match find(tenant_id, id).await? {
        Some(supplier) if supplier.status == SupplierStatus::Active => Ok(supplier),
        _ => laravel::validation::invalid!(supplier_id => "Choose an active supplier."),
    }
}
