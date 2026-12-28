//! The places in a branch that hold stock. One level only: a rack or bin is a location with its own code.
pub mod handlers;

use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Storage {
    Ambient,
    Refrigerated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum LocationStatus {
    Active,
    Inactive,
}

#[model]
pub struct Location {
    pub id: i64,
    #[serde(skip)]
    pub tenant_id: i64,
    pub branch_id: i64,
    pub code: String,
    pub name: String,
    pub storage: Storage,
    pub status: LocationStatus,
    #[serde(skip)]
    pub created_at: Timestamp,
    #[serde(skip)]
    pub updated_at: Timestamp,
}

pub async fn create(
    tenant_id: i64,
    branch_id: i64,
    code: &str,
    name: &str,
    storage: Storage,
) -> laravel::Result<Location> {
    create!(Location {
        tenant_id,
        branch_id,
        code,
        name,
        storage,
        status: LocationStatus::Active
    })
    .await
}

/// An active location of the branch, or a 422 on `location_id`.
pub async fn active(tenant_id: i64, branch_id: i64, id: i64) -> laravel::Result<Location> {
    let found = Location::query()
        .filter(Location::tenant_id.eq(tenant_id) & Location::branch_id.eq(branch_id) & Location::id.eq(id))
        .first()
        .await?
        .filter(|location| location.status == LocationStatus::Active);

    match found {
        Some(location) => Ok(location),
        None => laravel::validation::invalid!(location_id => "Choose an active location of this branch."),
    }
}
