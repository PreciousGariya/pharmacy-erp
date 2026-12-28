//! A branch's online shop and the orders from it. Design: docs/adr/008-saas-and-online-orders.md
//!
//! [`shop`] speaks with strangers, [`handlers`] with the people of the pharmacy. An order is a request:
//! only the normal checkout sells.
pub mod handlers;
pub mod shop;

use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::modules::compliance::Policy;
use crate::modules::inventory::release;
use crate::modules::medicines::{Classification, Medicine, MedicineStatus};

/// What an accepted order's stock reservations name as their document.
pub const REFERENCE: &str = "online_order";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    /// Waits for the pharmacy. No stock is kept for it.
    Placed,
    /// Its stock is reserved.
    Accepted,
    Rejected,
    Cancelled,
    Collected,
    /// Never stored: what `placed` and `accepted` are after their time.
    Expired,
}

/// What an order is at a moment. The time decides, not a job that could be late.
pub fn status_at(status: OrderStatus, expires_at: Timestamp, now: Timestamp) -> OrderStatus {
    match status {
        OrderStatus::Placed | OrderStatus::Accepted if expires_at <= now => OrderStatus::Expired,
        other => other,
    }
}

/// Whether a medicine may be offered online, and then whether it needs a prescription. The reason when not.
pub fn offer(medicine: &Medicine, policies: &[Policy]) -> Result<bool, &'static str> {
    if medicine.status != MedicineStatus::Active {
        return Err("It’s discontinued.");
    }
    if medicine.gst_rate.is_none() {
        return Err("It has no GST rate.");
    }
    match medicine.classification {
        Classification::Unclassified => Err("A pharmacist must set its class first."),
        Classification::OverTheCounter if medicine.prescription_required => {
            Err("It needs a prescription, but its class has no rules for online orders.")
        }
        Classification::OverTheCounter => Ok(false),
        class => match policies.iter().find(|policy| policy.classification == class) {
            Some(policy) if policy.allowed && policy.online => Ok(true),
            _ => Err("The branch’s rules don’t allow its class online."),
        },
    }
}

/// Locks an order that a sale fulfils, or fails with a 409. Call it after locking the medicines.
pub async fn lock_accepted(tenant_id: i64, branch_id: i64, id: i64) -> laravel::Result<()> {
    let (status, expires_at) = lock(tenant_id, branch_id, id).await?;
    if status_at(status, expires_at, laravel::now().timestamp()) != OrderStatus::Accepted {
        laravel::abort!(409, "This online order isn't waiting to be collected.");
    }

    Ok(())
}

async fn lock(tenant_id: i64, branch_id: i64, id: i64) -> laravel::Result<(OrderStatus, Timestamp)> {
    db::query!(
        "SELECT status, expires_at FROM online_orders
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
    )
    .select_one_as::<(OrderStatus, Timestamp)>()
    .await?
    .or_abort(404)
}

/// Ends a locked order with its sale and frees what was reserved for it.
pub async fn collect(tenant_id: i64, id: i64, sale_id: i64) -> laravel::Result<()> {
    let (status, now) = (OrderStatus::Collected, laravel::now());
    db::query!(
        "UPDATE online_orders SET status = {status}, sale_id = {sale_id}, updated_at = {now}
         WHERE tenant_id = {tenant_id} AND id = {id}"
    )
    .update()
    .await?;

    release(tenant_id, (REFERENCE, id)).await
}
