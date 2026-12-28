use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde_json::{Value, json};

use super::{Batch, BatchInput, BatchStatus, find_or_create};
use crate::modules::compliance::recalls;
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, inventory, medicines};

pub async fn index(tenancy: Tenancy, Params(medicine_id): Params<i64>) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::MedicinesView)?;
    let tenant_id = tenancy.tenant_id;
    medicines::find(tenant_id, &[medicine_id]).await?.pop().or_abort(404)?;
    let batches = db::query!(
        "SELECT * FROM medicine_batches WHERE tenant_id = {tenant_id} AND medicine_id = {medicine_id}
         ORDER BY expires_on DESC, id DESC LIMIT 200"
    )
    .select_as::<Batch>()
    .await?;

    Ok(Json(json!({ "data": batches })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewBatch {
    batch: BatchInput,
}

pub async fn store(
    tenancy: Tenancy,
    Params(medicine_id): Params<i64>,
    Valid(input): Valid<NewBatch>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    tenancy.here(Permission::InventoryAdjust)?;
    let id = db::transaction(async |_| {
        inventory::lock_medicines(tenancy.tenant_id, &[medicine_id]).await?;

        find_or_create(&tenancy, medicine_id, &input.batch).await
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditBatch {
    status: Sometimes<BatchStatus>,
    price: Sometimes<Decimal>,
    #[validate(required, max_length(500))]
    reason: String,
    /// The maker's or authority's notice, for a recall.
    #[validate(max_length(255))]
    notice: Option<String>,
}

/// Blocks, recalls or reprices a batch in every branch. Its number, expiry and MRP never change.
pub async fn update(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<EditBatch>,
) -> laravel::Result<Json<Value>> {
    tenancy.here(Permission::InventoryApprove)?;
    let tenant_id = tenancy.tenant_id;
    let (status, price) = (input.status.present().copied(), input.price.present().cloned());

    let batch = db::transaction(async |_| {
        let medicine_id =
            db::query!("SELECT medicine_id FROM medicine_batches WHERE tenant_id = {tenant_id} AND id = {id}")
                .scalar::<i64>()
                .await?
                .or_abort(404)?;
        // A sale of this batch either finished before this change or sees it...
        inventory::lock_medicines(tenant_id, &[medicine_id]).await?;
        let before = find(tenant_id, id).await?;
        let mut after = before.clone();
        if let Some(status) = status {
            if status != before.status && recalls::is_in_force(tenant_id, id).await? {
                laravel::abort!(409, "This batch is recalled. Withdraw the recall if it was a mistake.");
            }
            if status == BatchStatus::Recalled && before.status != BatchStatus::Recalled {
                recalls::open(&tenancy, id, &input.reason, input.notice.as_deref()).await?;
            }
            after.status = status;
        }
        if let Some(price) = price.clone() {
            if price < Decimal::from(0) || price > before.mrp || price != price.round(2) {
                invalid!(price => "Enter a price up to the MRP with at most 2 decimals.");
            }
            after.price = price;
        }

        let now = laravel::now();
        db::query!(
            "UPDATE medicine_batches SET status = {after.status}, price = {after.price}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(tenancy.event("batch.updated").target("batch", id).details(json!({
            "reason": input.reason,
            "before": { "status": before.status, "price": before.price },
            "after": { "status": after.status, "price": after.price },
        })))
        .await?;

        Ok(after)
    })
    .await?;

    Ok(Json(json!({ "data": batch })))
}

async fn find(tenant_id: i64, id: i64) -> laravel::Result<Batch> {
    db::query!("SELECT * FROM medicine_batches WHERE tenant_id = {tenant_id} AND id = {id} FOR UPDATE")
        .select_one_as::<Batch>()
        .await?
        .or_abort(404)
}
