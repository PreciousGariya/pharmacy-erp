use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{OrderStatus, REFERENCE, lock, offer, status_at};
use crate::modules::inventory::{lock_medicines, pick, release, reserve, saleable_lots};
use crate::modules::rbac::Permission;
use crate::modules::saas::{self, Feature};
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, compliance, medicines};

const SHOPKEEPERS: &[Permission] = &[Permission::BranchesManage, Permission::MedicinesUpdate];

#[derive(Serialize, db::FromRow)]
struct Shop {
    slug: String,
    open: bool,
    hold_hours: i32,
    notice: Option<String>,
}

/// The branch's shop, and what it offers. A medicine that may not be offered any more says why.
pub async fn show(tenancy: Tenancy) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(SHOPKEEPERS)?);
    let shop = db::query!(
        "SELECT slug, open, hold_hours, notice FROM shops WHERE tenant_id = {tenant_id} AND branch_id = {branch_id}"
    )
    .select_one_as::<Shop>()
    .await?;
    // shortcut: every published medicine at once, page it when a branch offers thousands...
    let ids =
        db::query!("SELECT medicine_id FROM catalogue_items WHERE tenant_id = {tenant_id} AND branch_id = {branch_id}")
            .select_as::<i64>()
            .await?;
    let policies = compliance::policies(tenant_id, branch_id, tenancy.today()?).await?;
    let mut offered = medicines::find(tenant_id, &ids).await?;
    offered.sort_by(|a, b| a.name.cmp(&b.name));
    let offered: Vec<_> = offered
        .iter()
        .map(|medicine| {
            json!({ "id": medicine.id, "name": medicine.name, "sku": medicine.sku, "problem": offer(medicine, &policies).err() })
        })
        .collect();

    Ok(Json(json!({
        "data": {
            "shop": shop, "medicines": offered,
            "in_plan": saas::has(tenant_id, Feature::OnlineOrders).await?,
        }
    })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct ShopInput {
    #[validate(regex(r"\A[a-z0-9-]{3,63}\z"))]
    slug: String,
    open: bool,
    /// How long an order waits, first for an answer and then to be collected.
    #[validate(min_value(1), max_value(168))]
    hold_hours: i32,
    #[validate(max_length(500))]
    notice: Option<String>,
}

pub async fn update(tenancy: Tenancy, Valid(input): Valid<ShopInput>) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::BranchesManage)?);
    if input.open {
        saas::require(tenant_id, Feature::OnlineOrders).await?;
        compliance::standing(tenant_id, branch_id, tenancy.today()?)
            .await?
            .check()?;
    }

    db::transaction(async |_| {
        let known = db::query!("SELECT id FROM shops WHERE branch_id = {branch_id} FOR UPDATE")
            .scalar::<i64>()
            .await?;
        let now = laravel::now();
        let saved = match known {
            Some(id) => {
                db::query!(
                    "UPDATE shops SET slug = {input.slug}, open = {input.open}, hold_hours = {input.hold_hours},
                         notice = {input.notice}, updated_at = {now}
                     WHERE id = {id}"
                )
                .statement()
                .await
            }
            None => {
                db::query!(
                    "INSERT INTO shops (tenant_id, branch_id, slug, open, hold_hours, notice, created_at, updated_at)
                     VALUES ({tenant_id}, {branch_id}, {input.slug}, {input.open}, {input.hold_hours}, {input.notice},
                         {now}, {now})"
                )
                .statement()
                .await
            }
        };
        match saved {
            Err(error) if db::is_unique_violation(&error) => invalid!(slug => "Another shop has this address."),
            other => other?,
        };
        audit::record(
            tenancy
                .event("shop.updated")
                .branch(branch_id)
                .target("branch", branch_id)
                .details(json!(input)),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[validate(authenticated)]
pub struct Publishing {
    published: bool,
}

pub async fn publish(
    tenancy: Tenancy,
    Params(medicine_id): Params<i64>,
    Valid(input): Valid<Publishing>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::MedicinesUpdate)?);
    let found = medicines::find(tenant_id, &[medicine_id]).await?;
    let medicine = found.first().or_abort(404)?;
    if input.published {
        let policies = compliance::policies(tenant_id, branch_id, tenancy.today()?).await?;
        if let Err(reason) = offer(medicine, &policies) {
            return Err(laravel::abort_with(
                409,
                format!("{} can’t be offered online. {reason}", medicine.name),
            ));
        }
    }

    db::transaction(async |_| {
        let now = laravel::now();
        if input.published {
            db::query!(
                "INSERT IGNORE INTO catalogue_items (tenant_id, branch_id, medicine_id, published_by, created_at)
                 VALUES ({tenant_id}, {branch_id}, {medicine_id}, {tenancy.user_id}, {now})"
            )
            .statement()
            .await?;
        } else {
            db::query!(
                "DELETE FROM catalogue_items
                 WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND medicine_id = {medicine_id}"
            )
            .delete()
            .await?;
        }
        audit::record(
            tenancy
                .event("catalogue.changed")
                .branch(branch_id)
                .target("medicine", medicine_id)
                .details(json!({ "published": input.published })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[laravel::query]
pub struct Page {
    /// Only orders that wait for an answer or to be collected.
    waiting: Option<bool>,
    before: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    number: String,
    status: OrderStatus,
    name: String,
    phone: String,
    estimate: Decimal,
    reason: Option<String>,
    expires_at: Timestamp,
    sale_id: Option<i64>,
    created_at: Timestamp,
}

#[derive(Serialize, db::FromRow)]
struct ItemRow {
    #[serde(skip)]
    online_order_id: i64,
    medicine_id: i64,
    medicine: String,
    unit_id: i64,
    unit_name: String,
    unit_quantity: i64,
    quantity: i32,
    needs_prescription: bool,
}

pub async fn orders(tenancy: Tenancy, Query(page): Query<Page>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::SalesPost)?);
    let (before, waiting, now) = (
        page.before.unwrap_or(i64::MAX),
        page.waiting.unwrap_or(false),
        laravel::now(),
    );
    let mut rows = db::query!(
        "SELECT id, number, status, name, phone, estimate, reason, expires_at, sale_id, created_at FROM online_orders
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id < {before}
           AND (NOT {waiting} OR (status IN ('placed', 'accepted') AND expires_at > {now}))
         ORDER BY id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);
    let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
    if ids.is_empty() {
        return Ok(Json(json!({ "data": [], "next_before": null })));
    }
    let items = db::query!(
        "SELECT i.online_order_id, i.medicine_id, m.name AS medicine, i.unit_id, i.unit_name, i.unit_quantity, i.quantity,
             (m.prescription_required OR m.classification IN ('schedule_h', 'schedule_h1', 'schedule_x')) AS needs_prescription
         FROM online_order_items i JOIN medicines m ON m.id = i.medicine_id
         WHERE i.tenant_id = {tenant_id} AND i.online_order_id IN ({...ids}) ORDER BY i.id"
    )
    .select_as::<ItemRow>()
    .await?;
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["status"] = json!(status_at(row.status, row.expires_at, now.timestamp()));
            value["items"] = json!(
                items
                    .iter()
                    .filter(|item| item.online_order_id == row.id)
                    .collect::<Vec<_>>()
            );
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    accept: bool,
    /// The customer sees it. Needed to turn an order down.
    #[validate(max_length(500))]
    reason: Option<String>,
}

/// Accepts an order and reserves its stock, or turns it down, also after it was accepted.
pub async fn decide(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Decision>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::SalesPost)?);
    let today = tenancy.today()?;
    if !input.accept && input.reason.as_deref().unwrap_or("").trim().is_empty() {
        invalid!(reason => "Tell the customer why.");
    }

    db::transaction(async |_| {
        let items = db::query!(
            "SELECT medicine_id, unit_quantity * quantity FROM online_order_items
             WHERE tenant_id = {tenant_id} AND online_order_id = {id} ORDER BY id"
        )
        .select_as::<(i64, i64)>()
        .await?;
        let ids: Vec<_> = items.iter().map(|(medicine_id, _)| *medicine_id).collect();
        lock_medicines(tenant_id, &ids).await?;
        let (stored, expires_at) = lock(tenant_id, branch_id, id).await?;
        let now = laravel::now();
        let status = match (status_at(stored, expires_at, now.timestamp()), input.accept) {
            (OrderStatus::Placed, true) => OrderStatus::Accepted,
            (OrderStatus::Placed | OrderStatus::Accepted, false) => OrderStatus::Rejected,
            _ => laravel::abort!(409, "This order was already answered, or its time is over."),
        };
        if input.accept {
            compliance::standing(tenant_id, branch_id, today).await?.check()?;
            let policies = compliance::policies(tenant_id, branch_id, today).await?;
            for medicine in medicines::find(tenant_id, &ids).await? {
                match offer(&medicine, &policies) {
                    Ok(true) if !tenancy.can_in(Permission::PrescriptionsDispense, branch_id) => {
                        laravel::abort!(403, "Only a pharmacist can accept an order that needs a prescription.");
                    }
                    Ok(_) => {}
                    Err(reason) => {
                        return Err(laravel::abort_with(409, format!("{}: {reason}", medicine.name)));
                    }
                }
            }
            let mut lots = saleable_lots(tenant_id, branch_id, &ids, today, None).await?;
            let mut kept = Vec::new();
            for (medicine_id, quantity) in items {
                let Some(picked) = pick(&mut lots, medicine_id, None, quantity) else {
                    laravel::abort!(409, "There isn't enough stock for this order any more.");
                };
                kept.extend(picked);
            }
            let hours = db::query!("SELECT hold_hours FROM shops WHERE branch_id = {branch_id}")
                .scalar::<i32>()
                .await?
                .or_abort(409)?;
            let until = now.plus(i64::from(hours).hours()).timestamp();
            reserve(tenant_id, branch_id, (REFERENCE, id), &kept, until).await?;
            db::query!("UPDATE online_orders SET expires_at = {until} WHERE id = {id}")
                .update()
                .await?;
        } else {
            release(tenant_id, (REFERENCE, id)).await?;
        }
        db::query!(
            "UPDATE online_orders SET status = {status}, reason = {input.reason}, decided_by = {tenancy.user_id},
                 decided_at = {now}, updated_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event("online_order.decided")
                .branch(branch_id)
                .target("online_order", id)
                .details(json!({ "status": status })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
