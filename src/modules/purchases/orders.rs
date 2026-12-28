use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{gst_rate, lookup, pack, sees_prices};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, suppliers};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::{money, sequences};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Submitted,
    Approved,
    Rejected,
    /// No more goods are expected.
    Closed,
}

#[laravel::input]
#[derive(Serialize)]
pub struct LineInput {
    medicine_id: i64,
    unit_id: i64,
    #[validate(min_value(1), max_value(1_000_000))]
    quantity: i64,
    unit_price: Decimal,
    discount_percent: Option<Decimal>,
    gst_rate: Option<Decimal>,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewOrder {
    supplier_id: i64,
    #[validate(max_length(500))]
    notes: Option<String>,
    #[validate(min_items(1), max_items(500))]
    lines: Vec<LineInput>,
}

pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<NewOrder>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PurchaseCreate)?);
    let ids: Vec<_> = input.lines.iter().map(|line| line.medicine_id).collect();

    let id = once(&tenancy, "purchase_order", &key, &input, async {
        suppliers::active(tenant_id, input.supplier_id).await?;
        let (medicines, units) = lookup(tenant_id, &ids).await?;
        let number = sequences::next(tenant_id, branch_id, "PO", tenancy.today()?).await?;
        let (status, now) = (OrderStatus::Submitted, laravel::now());
        let id = db::query!(
            "INSERT INTO purchase_orders (tenant_id, branch_id, supplier_id, number, status, notes, created_by,
                 created_at, updated_at)
             VALUES ({tenant_id}, {branch_id}, {input.supplier_id}, {number}, {status}, {input.notes},
                 {tenancy.user_id}, {now}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;

        for line in &input.lines {
            let (medicine, unit) = pack(&medicines, &units, line.medicine_id, line.unit_id)?;
            let gst_rate = gst_rate(line.gst_rate.as_ref(), medicine)?;
            let discount = line.discount_percent.clone().unwrap_or_else(money::zero);
            money::check(&line.unit_price, 4)?;
            money::check_percent(&discount)?;
            money::check_percent(&gst_rate)?;
            db::query!(
                "INSERT INTO purchase_order_items (tenant_id, purchase_order_id, medicine_id, unit_name, unit_quantity,
                     quantity, unit_price, discount_percent, gst_rate, received)
                 VALUES ({tenant_id}, {id}, {medicine.id}, {unit.name}, {unit.quantity}, {line.quantity},
                     {line.unit_price}, {discount}, {gst_rate}, 0)"
            )
            .insert()
            .await?;
        }
        audit::record(
            tenancy
                .event("purchase_order.submitted")
                .branch(branch_id)
                .target("purchase_order", id)
                .details(json!({ "number": number, "order": input })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    status: OrderStatus,
}

/// Approves or rejects a submitted order, or closes an approved one that won't be delivered in full.
pub async fn decide(
    tenancy: Tenancy,
    Params(id): Params<i64>,
    Valid(input): Valid<Decision>,
) -> laravel::Result<StatusCode> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::PurchaseApprove)?);

    db::transaction(async |_| {
        let (status, created_by) = db::query!(
            "SELECT status, created_by FROM purchase_orders
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {id} FOR UPDATE"
        )
        .select_one_as::<(OrderStatus, i64)>()
        .await?
        .or_abort(404)?;
        match (status, input.status) {
            (OrderStatus::Submitted, OrderStatus::Approved) if created_by == tenancy.user_id => {
                laravel::abort!(403, "Someone else must approve what you submitted.")
            }
            (OrderStatus::Submitted, OrderStatus::Approved | OrderStatus::Rejected)
            | (OrderStatus::Approved, OrderStatus::Closed) => {}
            _ => laravel::abort!(409, "The order isn't in a state that allows this."),
        }

        let now = laravel::now();
        db::query!(
            "UPDATE purchase_orders SET status = {input.status}, decided_by = {tenancy.user_id}, updated_at = {now}
             WHERE tenant_id = {tenant_id} AND id = {id}"
        )
        .update()
        .await?;
        audit::record(
            tenancy
                .event("purchase_order.decided")
                .branch(branch_id)
                .target("purchase_order", id)
                .details(json!({ "before": status, "after": input.status })),
        )
        .await
    })
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, db::FromRow)]
struct Row {
    id: i64,
    number: String,
    status: OrderStatus,
    supplier_id: i64,
    supplier: String,
    notes: Option<String>,
    created_by: i64,
    created_at: Timestamp,
}

#[derive(Serialize, db::FromRow)]
struct LineRow {
    id: i64,
    #[serde(skip)]
    purchase_order_id: i64,
    medicine_id: i64,
    medicine: String,
    unit_name: String,
    unit_quantity: i64,
    quantity: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit_price: Option<Decimal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    discount_percent: Option<Decimal>,
    gst_rate: Decimal,
    received: i64,
}

#[laravel::query]
pub struct Filter {
    status: Option<OrderStatus>,
    before: Option<i64>,
}

pub async fn index(tenancy: Tenancy, Query(filter): Query<Filter>) -> laravel::Result<Json<Value>> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here_any(suppliers::handlers::VIEWERS)?);
    let (status, before) = (filter.status, filter.before.unwrap_or(i64::MAX));
    let mut rows = db::query!(
        "SELECT o.id, o.number, o.status, o.supplier_id, s.name AS supplier, o.notes, o.created_by, o.created_at
         FROM purchase_orders o JOIN suppliers s ON s.id = o.supplier_id
         WHERE o.tenant_id = {tenant_id} AND o.branch_id = {branch_id} AND o.id < {before}
           AND ({status} IS NULL OR o.status = {status})
         ORDER BY o.id DESC LIMIT 26"
    )
    .select_as::<Row>()
    .await?;
    let more = rows.len() > 25;
    rows.truncate(25);
    let next = rows.last().filter(|_| more).map(|row| row.id);

    let (ids, prices) = (rows.iter().map(|row| row.id).collect::<Vec<_>>(), sees_prices(&tenancy));
    let lines = if ids.is_empty() {
        Vec::new()
    } else {
        db::query!(
            "SELECT i.id, i.purchase_order_id, i.medicine_id, m.name AS medicine, i.unit_name, i.unit_quantity,
                 i.quantity, IF({prices}, i.unit_price, NULL) AS unit_price,
                 IF({prices}, i.discount_percent, NULL) AS discount_percent, i.gst_rate, i.received
             FROM purchase_order_items i JOIN medicines m ON m.id = i.medicine_id
             WHERE i.tenant_id = {tenant_id} AND i.purchase_order_id IN ({...ids}) ORDER BY i.id"
        )
        .select_as::<LineRow>()
        .await?
    };
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut value = json!(row);
            value["lines"] = json!(
                lines
                    .iter()
                    .filter(|line| line.purchase_order_id == row.id)
                    .collect::<Vec<_>>()
            );
            value
        })
        .collect();

    Ok(Json(json!({ "data": data, "next_before": next })))
}

/// An approved order's line that goods arrive for.
#[derive(Clone, Debug, db::FromRow)]
pub(super) struct OpenLine {
    pub id: i64,
    pub medicine_id: i64,
    pub unit_name: String,
    pub unit_quantity: i64,
    pub quantity: i64,
    pub unit_price: Decimal,
    pub discount_percent: Decimal,
    pub gst_rate: Decimal,
    pub received: i64,
}

/// The lines of an approved order of this supplier. It takes no lock: `add_received` checks again.
pub(super) async fn open_lines(
    tenant_id: i64,
    branch_id: i64,
    supplier_id: i64,
    id: i64,
) -> laravel::Result<Vec<OpenLine>> {
    let status = db::query!(
        "SELECT status FROM purchase_orders
         WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND supplier_id = {supplier_id} AND id = {id}"
    )
    .scalar::<OrderStatus>()
    .await?;
    if status != Some(OrderStatus::Approved) {
        invalid!(purchase_order_id => "Choose an approved order of this supplier.");
    }

    db::query!(
        "SELECT id, medicine_id, unit_name, unit_quantity, quantity, unit_price, discount_percent, gst_rate, received
         FROM purchase_order_items WHERE tenant_id = {tenant_id} AND purchase_order_id = {id} ORDER BY id"
    )
    .select_as::<OpenLine>()
    .await
}

/// Counts received goods on the order, and closes it once everything arrived.
pub(super) async fn add_received(tenant_id: i64, order_id: i64, received: &[(i64, i64)]) -> laravel::Result<()> {
    for (line_id, quantity) in received {
        let updated = db::query!(
            "UPDATE purchase_order_items SET received = received + {quantity}
             WHERE tenant_id = {tenant_id} AND id = {line_id} AND received + {quantity} <= quantity * unit_quantity"
        )
        .update()
        .await?;
        if updated == 0 {
            laravel::abort!(
                409,
                "This is more than was ordered. Receive the rest without the order."
            );
        }
    }

    let (closed, now) = (OrderStatus::Closed, laravel::now());
    db::query!(
        "UPDATE purchase_orders SET status = {closed}, updated_at = {now}
         WHERE tenant_id = {tenant_id} AND id = {order_id} AND NOT EXISTS (
             SELECT 1 FROM purchase_order_items i
             WHERE i.purchase_order_id = {order_id} AND i.received < i.quantity * i.unit_quantity
         )"
    )
    .update()
    .await?;

    Ok(())
}
