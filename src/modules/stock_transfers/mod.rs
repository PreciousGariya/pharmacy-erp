//! Stock on its way between two branches. While in transit it belongs to neither: it left the sender's
//! ledger, and `transfer_lots` keeps what the receiver still has to take in.
pub mod handlers;

use laravel::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TransferStatus {
    Requested,
    Approved,
    Rejected,
    Dispatched,
    /// Everything arrived, or an approver accepted the shortage.
    Closed,
}
