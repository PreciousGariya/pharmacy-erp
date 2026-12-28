//! The public side: no session, so nothing here may tell more than a shop window.
use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::{OrderStatus, REFERENCE, offer, status_at};
use crate::modules::audit::{self, Event};
use crate::modules::compliance::{self, Policy, Standing};
use crate::modules::inventory::{Lot, pick, release, saleable_lots};
use crate::modules::medicines::{self, Medicine};
use crate::modules::saas::{self, Feature};
use crate::shared::signature::sha256;
use crate::shared::{contains, money, sequences};

const PER_PAGE: i64 = 24;
/// Orders that wait for an answer. More than this is a flood, not trade.
const MAX_WAITING: i64 = 200;

#[derive(db::FromRow)]
struct Shop {
    tenant_id: i64,
    branch_id: i64,
    timezone: String,
    hold_hours: i32,
    tenant: String,
    branch: String,
    address: Option<String>,
    phone: Option<String>,
    drug_licence: Option<String>,
    notice: Option<String>,
}

impl Shop {
    fn today(&self) -> laravel::Result<Date> {
        Ok(laravel::now().in_tz(&self.timezone)?.date())
    }
}

/// An open shop with the branch's standing. Any other answers 404, whatever the reason.
async fn open(slug: &str) -> laravel::Result<(Shop, Standing)> {
    let shop = db::query!(
        "SELECT s.tenant_id, s.branch_id, t.timezone, s.hold_hours, t.name AS tenant, b.name AS branch, b.address,
             b.phone, b.drug_licence, s.notice
         FROM shops s
         JOIN tenants t ON t.id = s.tenant_id
         JOIN branches b ON b.id = s.branch_id
         WHERE s.slug = {slug} AND s.open AND t.status = 'active' AND b.status = 'active'"
    )
    .select_one_as::<Shop>()
    .await?
    .or_abort(404)?;
    laravel::abort_unless(saas::has(shop.tenant_id, Feature::OnlineOrders).await?, 404)?;
    let standing = compliance::standing(shop.tenant_id, shop.branch_id, shop.today()?).await?;
    laravel::abort_unless(standing.check().is_ok(), 404)?;

    Ok((shop, standing))
}

#[laravel::query]
pub struct Search {
    search: Option<String>,
    offset: Option<i64>,
}

pub async fn show(Params(slug): Params<String>, Query(query): Query<Search>) -> laravel::Result<Json<Value>> {
    let (shop, standing) = open(&slug).await?;
    let (tenant_id, branch_id, today) = (shop.tenant_id, shop.branch_id, shop.today()?);
    let like = contains(query.search.as_deref().unwrap_or(""));
    let (offset, limit) = (query.offset.unwrap_or(0).max(0), PER_PAGE + 1);
    let mut ids = db::query!(
        "SELECT m.id FROM catalogue_items c JOIN medicines m ON m.id = c.medicine_id
         WHERE c.tenant_id = {tenant_id} AND c.branch_id = {branch_id}
           AND (m.name LIKE {like} OR m.generic_name LIKE {like})
         ORDER BY m.name, m.id LIMIT {limit} OFFSET {offset}"
    )
    .select_as::<i64>()
    .await?;
    let next = (ids.len() as i64 == limit).then_some(offset + PER_PAGE);
    ids.truncate(PER_PAGE as usize);

    let policies = compliance::policies(tenant_id, branch_id, today).await?;
    let medicines = medicines::find(tenant_id, &ids).await?;
    let units = medicines::units(tenant_id, &ids).await?;
    let lots = saleable_lots(tenant_id, branch_id, &ids, today, None).await?;
    let data: Vec<_> = ids
        .iter()
        .filter_map(|id| medicines.iter().find(|medicine| medicine.id == *id))
        .filter_map(|medicine| Some((medicine, offer(medicine, &policies).ok()?)))
        .map(|(medicine, needs_prescription)| {
            let packs: Vec<_> = units
                .iter()
                .filter(|unit| unit.medicine_id == medicine.id && unit.saleable)
                .map(|unit| {
                    let price = estimate(&mut lots.clone(), medicine, unit.quantity);
                    json!({ "unit_id": unit.id, "name": unit.name, "quantity": unit.quantity, "price": price })
                })
                .collect();
            json!({
                "medicine_id": medicine.id, "name": medicine.name, "generic_name": medicine.generic_name,
                "form": medicine.form, "manufacturer": medicine.manufacturer,
                "needs_prescription": needs_prescription, "packs": packs,
            })
        })
        .collect();

    Ok(Json(json!({
        "shop": {
            "tenant": shop.tenant, "branch": shop.branch, "address": shop.address, "phone": shop.phone,
            "drug_licence": shop.drug_licence, "notice": shop.notice, "hold_hours": shop.hold_hours,
            "trial": !standing.is_live(),
        },
        "data": data, "next_offset": next,
    })))
}

/// What the quantity costs from the stock that expires first, or `None` without enough stock.
fn estimate(lots: &mut [Lot], medicine: &Medicine, quantity: i64) -> Option<Decimal> {
    let picked = pick(lots, medicine.id, None, quantity)?;

    Some(picked.iter().fold(money::zero(), |sum, (lot, quantity)| {
        sum + money::price_of(&lot.price, lot.price_quantity, *quantity)
    }))
}

#[laravel::input]
#[derive(Serialize)]
pub struct Item {
    medicine_id: i64,
    unit_id: i64,
    #[validate(min_value(1), max_value(50))]
    quantity: i32,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(anyone)]
pub struct NewOrder {
    /// A random key the customer's browser made. Whoever has it may see and cancel the order.
    #[validate(regex(r"\A[A-Za-z0-9-]{32,64}\z"))]
    token: String,
    #[validate(required, max_length(255))]
    name: String,
    #[validate(regex(r"\A\+?[0-9 ]{8,20}\z"))]
    phone: String,
    #[validate(min_items(1), max_items(20))]
    items: Vec<Item>,
}

/// Takes a request for goods. It reserves nothing until the pharmacy accepts it.
pub async fn store(
    Params(slug): Params<String>,
    Valid(input): Valid<NewOrder>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (shop, _) = open(&slug).await?;
    let (tenant_id, branch_id, today) = (shop.tenant_id, shop.branch_id, shop.today()?);
    let token_hash = sha256(input.token.as_bytes());
    let request_hash = sha256(serde_json::to_string(&json!([slug, input]))?.as_bytes());
    let ids: Vec<_> = input.items.iter().map(|item| item.medicine_id).collect();
    let policies = compliance::policies(tenant_id, branch_id, today).await?;

    db::transaction(async |_| {
        // The same order again: the first answer was lost...
        let known = db::query!("SELECT request_hash FROM online_orders WHERE token_hash = {token_hash}")
            .scalar::<String>()
            .await?;
        if let Some(known) = known {
            return if known == request_hash {
                Ok(())
            } else {
                Err(laravel::abort_with(409, "This order was already sent.".to_owned()))
            };
        }
        let now = laravel::now();
        let waiting = db::query!(
            "SELECT COUNT(*) FROM online_orders WHERE tenant_id = {tenant_id} AND branch_id = {branch_id}
               AND status = 'placed' AND expires_at > {now}"
        )
        .scalar::<i64>()
        .await?;
        if waiting.unwrap_or(0) >= MAX_WAITING {
            laravel::abort!(
                409,
                "The pharmacy has too many orders to answer. Try again later, or call."
            );
        }
        place(&shop, &input, &ids, &policies, (&token_hash, &request_hash), today).await
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": find(&input.token).await? }))))
}

async fn place(
    shop: &Shop,
    input: &NewOrder,
    ids: &[i64],
    policies: &[Policy],
    (token_hash, request_hash): (&str, &str),
    today: Date,
) -> laravel::Result<()> {
    let (tenant_id, branch_id) = (shop.tenant_id, shop.branch_id);
    let published = db::query!(
        "SELECT medicine_id FROM catalogue_items
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND medicine_id IN ({...ids})"
    )
    .select_as::<i64>()
    .await?;
    let medicines = medicines::find(tenant_id, ids).await?;
    let units = medicines::units(tenant_id, ids).await?;
    let mut lots = saleable_lots(tenant_id, branch_id, ids, today, None).await?;

    let (mut total, mut lines) = (money::zero(), Vec::new());
    for item in &input.items {
        let medicine = medicines
            .iter()
            .filter(|medicine| published.contains(&medicine.id))
            .find(|medicine| medicine.id == item.medicine_id && offer(medicine, policies).is_ok());
        let unit = units
            .iter()
            .find(|unit| unit.id == item.unit_id && unit.medicine_id == item.medicine_id && unit.saleable);
        let (Some(medicine), Some(unit)) = (medicine, unit) else {
            invalid!(items => "This shop doesn't offer one of these any more.")
        };
        let Some(price) = estimate(&mut lots, medicine, i64::from(item.quantity) * unit.quantity) else {
            invalid!(items => format!("There isn't enough {} in stock.", medicine.name))
        };
        total += price;
        lines.push((item, unit));
    }

    let number = sequences::next(tenant_id, branch_id, "WO", today).await?;
    let (now, status) = (laravel::now(), OrderStatus::Placed);
    let expires_at = now.plus(i64::from(shop.hold_hours).hours()).timestamp();
    let id = db::query!(
        "INSERT INTO online_orders (tenant_id, branch_id, number, token_hash, request_hash, status, name, phone,
             estimate, expires_at, created_at, updated_at)
         VALUES ({tenant_id}, {branch_id}, {number}, {token_hash}, {request_hash}, {status}, {input.name},
             {input.phone}, {total}, {expires_at}, {now}, {now})"
    )
    .insert_returning_id()
    .await;
    let id = match id {
        Err(error) if db::is_unique_violation(&error) => laravel::abort!(409, "This order was already sent."),
        other => other?.or_abort(500)?,
    };
    for (item, unit) in lines {
        let inserted = db::query!(
            "INSERT INTO online_order_items (tenant_id, online_order_id, medicine_id, unit_id, unit_name, unit_quantity,
                 quantity)
             VALUES ({tenant_id}, {id}, {item.medicine_id}, {item.unit_id}, {unit.name}, {unit.quantity},
                 {item.quantity})"
        )
        .insert()
        .await;
        match inserted {
            Err(error) if db::is_unique_violation(&error) => invalid!(items => "List each pack once."),
            other => other?,
        };
    }
    audit::record(
        Event::new("online_order.placed", Some(tenant_id), None)
            .branch(branch_id)
            .target("online_order", id)
            .details(json!({ "number": number })),
    )
    .await
}

#[derive(db::FromRow)]
struct Order {
    id: i64,
    number: String,
    status: OrderStatus,
    estimate: Decimal,
    reason: Option<String>,
    expires_at: Timestamp,
    created_at: Timestamp,
    tenant: String,
    branch: String,
    address: Option<String>,
    phone: Option<String>,
}

#[derive(Serialize, db::FromRow)]
struct Line {
    medicine: String,
    unit_name: String,
    unit_quantity: i64,
    quantity: i32,
    needs_prescription: bool,
}

/// What the customer may see of their order. Their name and phone stay out, in case the link gets around.
async fn find(token: &str) -> laravel::Result<Value> {
    let token_hash = sha256(token.as_bytes());
    let order = db::query!(
        "SELECT o.id, o.number, o.status, o.estimate, o.reason, o.expires_at, o.created_at, t.name AS tenant,
             b.name AS branch, b.address, b.phone
         FROM online_orders o
         JOIN tenants t ON t.id = o.tenant_id
         JOIN branches b ON b.id = o.branch_id
         WHERE o.token_hash = {token_hash}"
    )
    .select_one_as::<Order>()
    .await?
    .or_abort(404)?;
    let lines = db::query!(
        "SELECT m.name AS medicine, i.unit_name, i.unit_quantity, i.quantity,
             (m.prescription_required OR m.classification IN ('schedule_h', 'schedule_h1', 'schedule_x')) AS needs_prescription
         FROM online_order_items i JOIN medicines m ON m.id = i.medicine_id
         WHERE i.online_order_id = {order.id} ORDER BY i.id"
    )
    .select_as::<Line>()
    .await?;

    Ok(json!({
        "number": order.number, "status": status_at(order.status, order.expires_at, laravel::now().timestamp()),
        "estimate": order.estimate, "reason": order.reason, "expires_at": order.expires_at,
        "created_at": order.created_at, "items": lines,
        "shop": { "tenant": order.tenant, "branch": order.branch, "address": order.address, "phone": order.phone },
    }))
}

#[laravel::input]
#[validate(anyone)]
pub struct Token {
    #[validate(required, max_length(64))]
    token: String,
}

/// A `POST`, because a key in an address would end up in access logs.
pub async fn status(Valid(input): Valid<Token>) -> laravel::Result<Json<Value>> {
    Ok(Json(json!({ "data": find(&input.token).await? })))
}

pub async fn cancel(Valid(input): Valid<Token>) -> laravel::Result<Json<Value>> {
    let token_hash = sha256(input.token.as_bytes());
    db::transaction(async |_| {
        let (id, tenant_id, branch_id, status, expires_at) = db::query!(
            "SELECT id, tenant_id, branch_id, status, expires_at FROM online_orders
             WHERE token_hash = {token_hash} FOR UPDATE"
        )
        .select_one_as::<(i64, i64, i64, OrderStatus, Timestamp)>()
        .await?
        .or_abort(404)?;
        let now = laravel::now();
        match status_at(status, expires_at, now.timestamp()) {
            OrderStatus::Placed | OrderStatus::Accepted => {}
            OrderStatus::Cancelled => return Ok(()),
            _ => laravel::abort!(409, "This order has already ended."),
        }
        let cancelled = OrderStatus::Cancelled;
        db::query!("UPDATE online_orders SET status = {cancelled}, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
        release(tenant_id, (REFERENCE, id)).await?;
        audit::record(
            Event::new("online_order.cancelled", Some(tenant_id), None)
                .branch(branch_id)
                .target("online_order", id)
                .details(json!({ "by": "customer" })),
        )
        .await
    })
    .await?;

    Ok(Json(json!({ "data": find(&input.token).await? })))
}
