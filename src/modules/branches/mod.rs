//! Branches of a tenant, with what their invoices show.
pub mod handlers;

use laravel::model::{create, model};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::modules::warehouse::{self, Storage};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BranchStatus {
    Active,
    Inactive,
}

#[model]
pub struct Branch {
    pub id: i64,
    #[serde(skip)]
    pub tenant_id: i64,
    pub code: String,
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub gstin: Option<String>,
    pub drug_licence: Option<String>,
    /// Begins the invoice numbers. A branch without one can't sell.
    pub invoice_prefix: Option<String>,
    /// The largest discount that needs no `sales.discount.override`.
    pub discount_limit: Decimal,
    pub status: BranchStatus,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

/// Creates an active branch and the location that holds its stock. Call it in a transaction.
pub async fn create(tenant_id: i64, code: &str, name: &str, address: Option<&str>) -> laravel::Result<Branch> {
    let short = code.len() <= 4 && code.bytes().all(|byte| byte.is_ascii_alphanumeric());
    let branch = create!(Branch {
        tenant_id,
        code,
        name,
        address,
        invoice_prefix: short.then_some(code),
        discount_limit: Decimal::from(0),
        status: BranchStatus::Active
    })
    .await?;
    warehouse::create(tenant_id, branch.id, "STORE", "Store", Storage::Ambient).await?;

    Ok(branch)
}
