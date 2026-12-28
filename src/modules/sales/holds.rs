//! Carts put aside. A hold keeps its stock for a while, but it isn't a sale and doesn't fix a price.
use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};

use super::cart::{CartItem, Claims, price};
use crate::modules::inventory::{lock_medicines, release, reserve};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::shared::idempotency::{IdempotencyKey, once};

/// What a hold's stock reservations name as their document.
pub const REFERENCE: &str = "held_sale";

/// shortcut: the same for every branch, make it a branch setting when one asks.
const MINUTES: i64 = 30;

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewHold {
    /// How the cashier will recognize it, such as a token number.
    #[validate(required, max_length(100))]
    label: String,
    #[validate(min_items(1), max_items(100))]
    items: Vec<CartItem>,
    /// The hold this cart was resumed from. The new one replaces it.
    hold_id: Option<i64>,
    prescription_id: Option<i64>,
    customer_id: Option<i64>,
}

pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewHold>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::SalesCreate)?);

    let id = once(&tenancy, "held_sale", &key, &input, async {
        let medicine_ids: Vec<_> = input.items.iter().map(|item| item.medicine_id).collect();
        lock_medicines(tenant_id, &medicine_ids).await?;
        let claims = Claims {
            hold_id: input.hold_id,
            prescription_id: input.prescription_id,
            customer_id: input.customer_id,
            online_order_id: None,
        };
        let priced = price(&tenancy, branch_id, &input.items, claims, tenancy.today()?).await?;
        if let Some(problem) = priced.lines.iter().find_map(|line| line.problem.clone()) {
            return Err(laravel::abort_with(409, problem));
        }
        if let Some(old) = input.hold_id {
            remove(tenant_id, branch_id, old).await?;
        }

        let (now, items) = (
            laravel::now(),
            json!({
                "items": input.items, "prescription_id": input.prescription_id, "customer_id": input.customer_id,
            }),
        );
        let expires_at = now.plus(MINUTES.minutes()).timestamp();
        let id = db::query!(
            "INSERT INTO held_sales (tenant_id, branch_id, label, items, created_by, expires_at, created_at)
             VALUES ({tenant_id}, {branch_id}, {input.label}, {items}, {tenancy.user_id}, {expires_at}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;
        let picked: Vec<_> = priced
            .lines
            .into_iter()
            .flat_map(|line| line.parts)
            .map(|part| (part.lot, part.quantity))
            .collect();
        reserve(tenant_id, branch_id, (REFERENCE, id), &picked, expires_at).await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

/// Deletes a hold and frees its stock. One that is already gone is fine.
pub async fn remove(tenant_id: i64, branch_id: i64, id: i64) -> laravel::Result<()> {
    let deleted =
        db::query!("DELETE FROM held_sales WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id}")
            .delete()
            .await?;
    if deleted > 0 {
        release(tenant_id, (REFERENCE, id)).await?;
    }

    Ok(())
}

pub async fn destroy(tenancy: Tenancy, Params(id): Params<i64>) -> laravel::Result<StatusCode> {
    let branch_id = tenancy.here(Permission::SalesCreate)?;
    db::transaction(async |_| remove(tenancy.tenant_id, branch_id, id).await).await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    label: String,
    items: Value,
    expires_at: Timestamp,
    created_at: Timestamp,
}

/// The branch's carts that still hold their stock.
pub async fn index(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::SalesCreate)?);
    let now = laravel::now();
    let holds = db::query!(
        "SELECT id, label, items, expires_at, created_at FROM held_sales
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND expires_at > {now} ORDER BY id LIMIT 100"
    )
    .select_as::<Row>()
    .await?;

    Ok(Json(json!({ "data": holds })))
}
