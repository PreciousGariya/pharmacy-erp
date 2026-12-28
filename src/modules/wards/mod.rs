//! Stock for hospital wards. It is consumption at cost, not a sale (ADR-007). Medicines for one
//! patient go through an order instead.
pub mod handlers;

use laravel::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum WardStatus {
    Active,
    Inactive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    Requested,
    Issued,
    Rejected,
}
