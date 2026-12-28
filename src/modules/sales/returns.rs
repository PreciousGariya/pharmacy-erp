use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::checkout::REFERENCE;
use crate::modules::accounting::{self, Account, Entry, Party, credit, debit};
use crate::modules::inventory::{Bucket, MovementKind, Place, Source, lock_batches, restore};
use crate::modules::rbac::Permission;
use crate::modules::tenants::Tenancy;
use crate::modules::{audit, hmis};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::{money, sequences};

#[laravel::input]
#[derive(Serialize)]
pub struct LineInput {
    sale_item_id: i64,
    /// Base units.
    #[validate(min_value(1), max_value(1_000_000_000))]
    quantity: i64,
    /// `quarantine` or `damaged`. Someone checks goods before they can be sold again.
    bucket: Bucket,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct NewReturn {
    #[validate(required, max_length(500))]
    reason: String,
    #[validate(min_items(1), max_items(100))]
    lines: Vec<LineInput>,
}

#[derive(db::FromRow)]
struct Item {
    id: i64,
    batch_id: i64,
    location_id: i64,
    quantity: i64,
    returned: i64,
    total: Decimal,
    tax: Decimal,
}

/// Takes goods of one sale back and credits what the customer paid for them.
pub async fn store(
    tenancy: Tenancy,
    Params(sale_id): Params<i64>,
    key: IdempotencyKey,
    Valid(input): Valid<NewReturn>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::SalesReturn)?);
    if input.lines.iter().any(|line| line.bucket == Bucket::Saleable) {
        invalid!(lines => "Returned goods go to quarantine first.");
    }
    let today = tenancy.today()?;

    let id = once(&tenancy, "sale_return", &key, &json!([sale_id, input]), async {
        let batch_ids = db::query!(
            "SELECT DISTINCT batch_id FROM sale_items WHERE tenant_id = {tenant_id} AND sale_id = {sale_id}"
        )
        .select_as::<i64>()
        .await?;
        lock_batches(tenant_id, &batch_ids).await?;
        let (sale_number, customer_id, encounter_id) = db::query!(
            "SELECT number, customer_id, encounter_id FROM sales
             WHERE tenant_id = {tenant_id} AND branch_id = {branch_id} AND id = {sale_id} FOR UPDATE"
        )
        .select_one_as::<(String, Option<i64>, Option<i64>)>()
        .await?
        .or_abort(404)?;
        let mut items = db::query!(
            "SELECT id, batch_id, location_id, quantity, returned, total, tax FROM sale_items
             WHERE tenant_id = {tenant_id} AND sale_id = {sale_id} FOR UPDATE"
        )
        .select_as::<Item>()
        .await?;

        let number = sequences::invoice(tenant_id, branch_id, "R", today).await?;
        let (now, zero) = (laravel::now(), money::zero());
        let id = db::query!(
            "INSERT INTO sale_returns (tenant_id, branch_id, sale_id, number, returned_on, reason, taxable, tax, total,
                 posted_by, created_at)
             VALUES ({tenant_id}, {branch_id}, {sale_id}, {number}, {today}, {input.reason}, {zero}, {zero}, {zero},
                 {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;

        let (mut total_taxable, mut total_tax, mut total_cost) = (money::zero(), money::zero(), money::zero());
        for line in &input.lines {
            let Some(item) = items.iter_mut().find(|item| item.id == line.sale_item_id) else {
                invalid!(lines => "Choose lines of this sale.")
            };
            if item.returned + line.quantity > item.quantity {
                laravel::abort!(409, "This is more than was sold and not yet returned.");
            }
            let total = money::share(&item.total, item.quantity, item.returned, line.quantity);
            let tax = money::share(&item.tax, item.quantity, item.returned, line.quantity);
            let taxable = &total - &tax;
            let line_id = db::query!(
                "INSERT INTO sale_return_items (tenant_id, sale_return_id, sale_item_id, bucket, quantity, taxable,
                     tax, total, cost)
                 VALUES ({tenant_id}, {id}, {item.id}, {line.bucket}, {line.quantity}, {taxable}, {tax}, {total}, 0)"
            )
            .insert_returning_id()
            .await?
            .or_abort(500)?;
            let source = Source {
                tenant_id,
                actor_user_id: tenancy.user_id,
                kind: MovementKind::SaleReturn,
                reference_type: "sale_return",
                reference_id: Some(id),
                line: line_id,
                reason: Some(&input.reason),
            };
            let place = Place {
                branch_id,
                location_id: item.location_id,
                batch_id: item.batch_id,
                bucket: line.bucket,
            };
            let cost = restore(&source, place, (REFERENCE, sale_id, item.id), line.quantity).await?;
            db::query!("UPDATE sale_return_items SET cost = {cost} WHERE id = {line_id}")
                .update()
                .await?;
            db::query!("UPDATE sale_items SET returned = returned + {line.quantity} WHERE id = {item.id}")
                .update()
                .await?;
            item.returned += line.quantity;
            total_cost += cost;
            total_taxable += taxable;
            total_tax += tax;
        }

        let total = &total_taxable + &total_tax;
        db::query!(
            "UPDATE sale_returns SET taxable = {total_taxable}, tax = {total_tax}, total = {total} WHERE id = {id}"
        )
        .update()
        .await?;
        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: today,
            reference_type: "sale_return",
            reference_id: Some(id),
            narration: &format!("Return {number} of sale {sale_number}"),
        };
        accounting::post(
            entry,
            &[
                debit(Account::Sales, &total_taxable),
                debit(Account::GstOutput, &total_tax),
                credit(Account::Receivable, &total).of(customer_id.map(Party::Customer)),
                debit(Account::Stock, &total_cost),
                credit(Account::CostOfGoods, &total_cost),
            ],
        )
        .await?;
        if let Some(encounter_id) = encounter_id {
            hmis::reverse_charge(tenant_id, encounter_id, id).await?;
        }
        audit::record(
            tenancy
                .event("sale_return.posted")
                .branch(branch_id)
                .target("sale_return", id)
                .details(json!({ "number": number, "sale_id": sale_id, "total": total, "return": input })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((StatusCode::CREATED, Json(json!({ "data": { "id": id } }))))
}
