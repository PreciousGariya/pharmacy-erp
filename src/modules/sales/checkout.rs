use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use super::cart::{CartItem, Claims, price};
use super::holds;
use crate::modules::accounting::{self, Account, Entry, Party, credit, debit};
use crate::modules::batches::days_after;
use crate::modules::branches::Branch;
use crate::modules::inventory::{Bucket, MovementKind, Place, Source, issue, lock_medicines};
use crate::modules::payments::{self, Direction, Document, Tender};
use crate::modules::rbac::Permission;
use crate::modules::tenants::{Tenancy, company};
use crate::modules::{audit, catalogue, customers, hmis, prescriptions};
use crate::shared::idempotency::{IdempotencyKey, once};
use crate::shared::{money, sequences};

/// What a sale's stock movements name as their document.
pub const REFERENCE: &str = "sale";

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Quote {
    #[validate(max_items(100))]
    items: Vec<CartItem>,
    hold_id: Option<i64>,
    prescription_id: Option<i64>,
    /// A wholesale customer has other prices.
    customer_id: Option<i64>,
    online_order_id: Option<i64>,
}

/// Prices a cart without selling it.
pub async fn quote(tenancy: Tenancy, Valid(input): Valid<Quote>) -> laravel::Result<Json<Value>> {
    let branch_id = tenancy.here(Permission::SalesCreate)?;
    let claims = Claims {
        hold_id: input.hold_id,
        prescription_id: input.prescription_id,
        customer_id: input.customer_id,
        online_order_id: input.online_order_id,
    };
    let priced = price(&tenancy, branch_id, &input.items, claims, tenancy.today()?).await?;

    Ok(Json(json!({ "data": priced })))
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Checkout {
    #[validate(min_items(1), max_items(100))]
    items: Vec<CartItem>,
    hold_id: Option<i64>,
    prescription_id: Option<i64>,
    /// Needed for what isn't paid now.
    customer_id: Option<i64>,
    /// The accepted online order that this sale fulfils.
    online_order_id: Option<i64>,
    #[validate(max_length(255))]
    customer_name: Option<String>,
    #[validate(max_length(30))]
    customer_phone: Option<String>,
    /// The total the customer was told. A checkout that comes to another one fails.
    expected_total: Decimal,
    #[validate(max_items(10))]
    payments: Vec<Tender>,
}

/// Sells a cart: takes the stock, numbers the invoice and records the money, all or nothing.
pub async fn store(
    tenancy: Tenancy,
    key: IdempotencyKey,
    Valid(input): Valid<Checkout>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let (tenant_id, branch_id) = (tenancy.tenant_id, tenancy.here(Permission::SalesPost)?);
    if !input.payments.is_empty() {
        tenancy.here(Permission::PaymentsCollect)?;
    }
    let today = tenancy.today()?;
    let mut paid = money::zero();
    for tender in &input.payments {
        tender.check()?;
        paid += &tender.amount;
    }

    let id = once(&tenancy, "sale", &key, &input, async {
        let medicine_ids: Vec<_> = input.items.iter().map(|item| item.medicine_id).collect();
        lock_medicines(tenant_id, &medicine_ids).await?;
        if let Some(prescription_id) = input.prescription_id {
            prescriptions::lock(tenant_id, branch_id, prescription_id).await?;
        }
        if let Some(order_id) = input.online_order_id {
            catalogue::lock_accepted(tenant_id, branch_id, order_id).await?;
        }
        let claims = Claims {
            hold_id: input.hold_id,
            prescription_id: input.prescription_id,
            customer_id: input.customer_id,
            online_order_id: input.online_order_id,
        };
        let priced = price(&tenancy, branch_id, &input.items, claims, today).await?;
        priced.standing.check()?;
        if let Some(line) = priced.lines.iter().find(|line| line.problem.is_some()) {
            let problem = line.problem.as_deref().unwrap_or_default();
            return Err(laravel::abort_with(409, format!("{}: {problem}", line.medicine)));
        }
        if priced.total != input.expected_total {
            return Err(laravel::abort_with(
                409,
                format!(
                    "The total is now {}. Check it with the customer.",
                    priced.total.round(2)
                ),
            ));
        }
        let bill_to = match &priced.encounter {
            Some(encounter) => Some(encounter.check(input.customer_id, !input.payments.is_empty())?),
            None => None,
        };
        let customer = match input.customer_id {
            Some(id) => Some(customers::lock_active(tenant_id, id).await?),
            None => None,
        };
        let party = customer.as_ref().map(|customer| Party::Customer(customer.id));
        let unpaid = &priced.total - &paid;
        if unpaid < money::zero() {
            invalid!(payments => "The payments are more than the total.");
        }
        if unpaid > money::zero() {
            let Some(customer) = &customer else {
                invalid!(payments => "The payments must add up to the total.")
            };
            let owed = accounting::balance(tenant_id, Party::Customer(customer.id)).await? + &unpaid;
            if owed > customer.credit_limit {
                laravel::abort!(409, "This is more credit than the customer may have.");
            }
        }
        let name = customer
            .as_ref()
            .map(|customer| customer.name.clone())
            .or(input.customer_name.clone());
        let phone = customer
            .as_ref()
            .map_or(input.customer_phone.clone(), |customer| customer.phone.clone());

        let branch = Branch::query()
            .filter(Branch::tenant_id.eq(tenant_id) & Branch::id.eq(branch_id))
            .first_or_fail()
            .await?;
        let company = company::find(tenant_id).await?;
        let seller = json!({
            "name": branch.name, "address": branch.address, "phone": branch.phone,
            "gstin": branch.gstin.as_ref().or(company.gstin.as_ref()), "drug_licence": branch.drug_licence,
            "live": priced.standing.is_live(), "company": company,
        });
        let buyer = customer.as_ref().map(|customer| {
            json!({
                "name": customer.name, "address": customer.address, "gstin": customer.gstin,
                "drug_licence": customer.drug_licence, "kind": customer.kind,
            })
        });
        let due_on = match &customer {
            Some(customer) if unpaid > money::zero() => Some(days_after(today, customer.credit_days)?),
            _ => None,
        };
        let encounter_id = priced.encounter.as_ref().map(|encounter| encounter.id);
        let number = sequences::invoice(tenant_id, branch_id, "", today).await?;
        let now = laravel::now();
        let id = db::query!(
            "INSERT INTO sales (tenant_id, branch_id, prescription_id, encounter_id, customer_id, number, sold_on,
                 customer_name, customer_phone, buyer, due_on, seller, discount, taxable, tax, total, sold_by, created_at)
             VALUES ({tenant_id}, {branch_id}, {input.prescription_id}, {encounter_id}, {input.customer_id},
                 {number}, {today}, {name}, {phone}, {buyer}, {due_on}, {seller}, {priced.discount}, {priced.taxable}, {priced.tax}, {priced.total},
                 {tenancy.user_id}, {now})"
        )
        .insert_returning_id()
        .await?
        .or_abort(500)?;

        let mut total_cost = money::zero();
        for (index, line) in (1_i32..).zip(&priced.lines) {
            for part in &line.parts {
                let lot = &part.lot;
                let item_id = db::query!(
                    "INSERT INTO sale_items (tenant_id, sale_id, line, medicine_id, batch_id, location_id,
                         medicine_name, hsn_code, classification, unit_name, unit_quantity, quantity, returned, mrp,
                         price, price_quantity, discount_percent, gst_rate, taxable, tax, total, cost, batch_reason)
                     VALUES ({tenant_id}, {id}, {index}, {line.medicine_id}, {lot.batch_id}, {lot.location_id},
                         {line.medicine}, {line.hsn_code}, {line.classification}, {line.unit_name},
                         {line.unit_quantity}, {part.quantity}, 0, {lot.mrp}, {lot.price}, {lot.price_quantity},
                         {line.discount_percent}, {line.gst_rate}, {part.taxable}, {part.tax}, {part.total}, 0,
                         {line.batch_reason})"
                )
                .insert_returning_id()
                .await?
                .or_abort(500)?;
                let source = Source {
                    tenant_id,
                    actor_user_id: tenancy.user_id,
                    kind: MovementKind::Sale,
                    reference_type: REFERENCE,
                    reference_id: Some(id),
                    line: item_id,
                    reason: None,
                };
                let place = Place {
                    branch_id,
                    location_id: lot.location_id,
                    batch_id: lot.batch_id,
                    bucket: Bucket::Saleable,
                };
                let mut cost = money::zero();
                for issued in issue(&source, place, part.quantity).await? {
                    cost += &issued.unit_cost * &Decimal::from(issued.quantity);
                }
                let cost = cost.round(2);
                total_cost += &cost;
                db::query!("UPDATE sale_items SET cost = {cost} WHERE id = {item_id}")
                    .update()
                    .await?;
            }
            if let Some(prescription_id) = input.prescription_id.filter(|_| line.needs_prescription) {
                prescriptions::dispense(tenant_id, prescription_id, line.medicine_id, line.quantity).await?;
            }
        }

        let entry = Entry {
            tenant_id,
            branch_id,
            posted_by: Some(tenancy.user_id),
            date: today,
            reference_type: REFERENCE,
            reference_id: Some(id),
            narration: &format!("Sale {number}"),
        };
        accounting::post(
            entry,
            &[
                debit(Account::Receivable, &priced.total).of(party),
                credit(Account::Sales, &priced.taxable),
                credit(Account::GstOutput, &priced.tax),
                debit(Account::CostOfGoods, &total_cost),
                credit(Account::Stock, &total_cost),
            ],
        )
        .await?;
        for tender in &input.payments {
            let payment_id = payments::record(&tenancy, branch_id, Direction::In, tender, party).await?;
            payments::allocate(tenant_id, branch_id, payment_id, Document::Sale(id), &tender.amount).await?;
        }
        if let Some(hold_id) = input.hold_id {
            holds::remove(tenant_id, branch_id, hold_id).await?;
        }
        if let Some(order_id) = input.online_order_id {
            catalogue::collect(tenant_id, order_id, id).await?;
        }
        if let (Some(encounter), Some(bill_to)) = (&priced.encounter, bill_to) {
            hmis::post_charge(tenant_id, encounter, id, bill_to).await?;
        }
        audit::record(
            tenancy
                .event("sale.posted")
                .branch(branch_id)
                .target("sale", id)
                .details(json!({ "number": number, "total": priced.total, "discount": priced.discount })),
        )
        .await?;

        Ok(id)
    })
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(json!({ "data": super::handlers::find(&tenancy, branch_id, id).await? })),
    ))
}
