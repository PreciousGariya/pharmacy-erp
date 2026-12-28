//! A hospital's information system. Design: docs/adr/007-hospital-and-wholesale.md
//!
//! [`service`] speaks with the system, [`handlers`] with the people of the pharmacy. Orders become
//! prescriptions and charges are sales, so stock and money have no second path.
pub mod handlers;
pub mod service;

use laravel::db;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationStatus {
    Active,
    Revoked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EncounterKind {
    /// Goes home the same day.
    Opd,
    /// Has a bed.
    Ipd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EncounterStatus {
    Open,
    Discharged,
}

/// What a checkout needs to know about the patient's visit.
#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct Encounter {
    pub id: i64,
    pub kind: EncounterKind,
    pub status: EncounterStatus,
    /// The hospital's account.
    pub customer_id: i64,
    pub hospital: String,
    #[serde(skip)]
    pub integration_id: i64,
    #[serde(skip)]
    pub external_id: String,
}

/// The visit an order belongs to. A posting locks it first, with `prescriptions::lock`.
pub async fn encounter(tenant_id: i64, id: i64) -> laravel::Result<Encounter> {
    db::query!(
        "SELECT e.id, e.kind, e.status, i.customer_id, c.name AS hospital, e.integration_id, e.external_id
         FROM encounters e
         JOIN integrations i ON i.id = e.integration_id
         JOIN customers c ON c.id = i.customer_id
         WHERE e.tenant_id = {tenant_id} AND e.id = {id}"
    )
    .select_one_as::<Encounter>()
    .await?
    .or_abort(404)
}

/// Who pays for a sale to a hospital patient.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BillTo {
    Hospital,
    Patient,
}

impl Encounter {
    /// Fails with a 409 for what would charge the patient twice or after the discharge.
    pub fn check(&self, customer_id: Option<i64>, is_paid_now: bool) -> laravel::Result<BillTo> {
        if self.status == EncounterStatus::Discharged {
            laravel::abort!(409, "This patient was discharged, so nothing more can be dispensed.");
        }
        let on_account = customer_id == Some(self.customer_id);
        if self.kind == EncounterKind::Ipd && !on_account {
            laravel::abort!(409, "What an inpatient gets goes on the hospital's account.");
        }
        if on_account && is_paid_now {
            laravel::abort!(409, "The hospital charges the patient for this, so take no payment.");
        }

        Ok(if on_account { BillTo::Hospital } else { BillTo::Patient })
    }
}

#[derive(Serialize, db::FromRow)]
struct Charged {
    line: i64,
    /// The hospital's own code.
    code: Option<String>,
    medicine: String,
    batch_no: String,
    expires_on: Date,
    quantity: i64,
    unit: String,
    taxable: Decimal,
    tax: Decimal,
    total: Decimal,
}

/// Tells the hospital about a sale. Call it in the sale's transaction, after its lines.
pub async fn post_charge(tenant_id: i64, encounter: &Encounter, sale_id: i64, bill_to: BillTo) -> laravel::Result<()> {
    let items = db::query!(
        "SELECT s.id AS line, (SELECT MIN(c.code) FROM integration_medicines c
                               WHERE c.integration_id = {encounter.integration_id} AND c.medicine_id = s.medicine_id) AS code,
             s.medicine_name AS medicine, b.batch_no, b.expires_on, s.quantity, u.name AS unit, s.taxable, s.tax, s.total
         FROM sale_items s
         JOIN medicine_batches b ON b.id = s.batch_id
         JOIN medicine_units u ON u.medicine_id = s.medicine_id AND u.quantity = 1
         WHERE s.tenant_id = {tenant_id} AND s.sale_id = {sale_id} ORDER BY s.id"
    )
    .select_as::<Charged>()
    .await?;
    let (number, total, order, live) = db::query!(
        "SELECT s.number, s.total, p.external_id, COALESCE(s.seller->>'$.live' = 'true', FALSE) FROM sales s
         LEFT JOIN prescriptions p ON p.id = s.prescription_id
         WHERE s.tenant_id = {tenant_id} AND s.id = {sale_id}"
    )
    .select_one_as::<(String, Decimal, Option<String>, bool)>()
    .await?
    .or_abort(500)?;

    push(
        tenant_id,
        encounter.integration_id,
        "charge.posted",
        json!({
            "encounter_id": encounter.external_id, "order_id": order, "number": number, "bill_to": bill_to,
            "total": total, "trial": !live, "items": items,
        }),
    )
    .await
}

/// Tells the hospital about goods that came back. Call it in the return's transaction.
pub async fn reverse_charge(tenant_id: i64, encounter_id: i64, return_id: i64) -> laravel::Result<()> {
    let encounter = encounter(tenant_id, encounter_id).await?;
    let items = db::query!(
        "SELECT s.id AS line, (SELECT MIN(c.code) FROM integration_medicines c
                               WHERE c.integration_id = {encounter.integration_id} AND c.medicine_id = s.medicine_id) AS code,
             s.medicine_name AS medicine, b.batch_no, b.expires_on, r.quantity, u.name AS unit, r.taxable, r.tax, r.total
         FROM sale_return_items r
         JOIN sale_items s ON s.id = r.sale_item_id
         JOIN medicine_batches b ON b.id = s.batch_id
         JOIN medicine_units u ON u.medicine_id = s.medicine_id AND u.quantity = 1
         WHERE r.tenant_id = {tenant_id} AND r.sale_return_id = {return_id} ORDER BY r.id"
    )
    .select_as::<Charged>()
    .await?;
    let (number, total, sale, customer_id) = db::query!(
        "SELECT r.number, r.total, s.number, s.customer_id FROM sale_returns r JOIN sales s ON s.id = r.sale_id
         WHERE r.tenant_id = {tenant_id} AND r.id = {return_id}"
    )
    .select_one_as::<(String, Decimal, String, Option<i64>)>()
    .await?
    .or_abort(500)?;
    let bill_to = if customer_id == Some(encounter.customer_id) {
        BillTo::Hospital
    } else {
        BillTo::Patient
    };

    push(
        tenant_id,
        encounter.integration_id,
        "charge.reversed",
        json!({
            "encounter_id": encounter.external_id, "number": number, "charge_number": sale, "bill_to": bill_to,
            "total": total, "items": items,
        }),
    )
    .await
}

/// Adds a message to the outbox. Its number is taken last in the transaction, so a reader who has
/// seen number 7 never misses a 6 that commits later.
async fn push(tenant_id: i64, integration_id: i64, kind: &str, payload: Value) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO integration_outbox_heads (integration_id, last_sequence) VALUES ({integration_id}, 1)
         ON DUPLICATE KEY UPDATE last_sequence = last_sequence + 1"
    )
    .statement()
    .await?;
    let sequence =
        db::query!("SELECT last_sequence FROM integration_outbox_heads WHERE integration_id = {integration_id}")
            .scalar::<i64>()
            .await?
            .or_abort(500)?;
    let now = laravel::now();
    db::query!(
        "INSERT INTO integration_outbox (tenant_id, integration_id, sequence, type, payload, created_at)
         VALUES ({tenant_id}, {integration_id}, {sequence}, {kind}, {payload}, {now})"
    )
    .insert()
    .await?;

    Ok(())
}
