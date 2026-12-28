//! What the hospital's system calls. Its signature is its only identity: there is no session or user.
//! Patient data passes here, so nothing of a message is logged or audited but its type and ID.
use laravel::axum::body::Bytes;
use laravel::axum::extract::OriginalUri;
use laravel::axum::http::{HeaderMap, Method, Uri};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::{crypt, db};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::{EncounterKind, EncounterStatus, IntegrationStatus};
use crate::modules::audit;
use crate::modules::prescriptions::PrescriptionStatus;
use crate::shared::{sequences, signature};

/// How far the clocks may differ, in seconds. An older request can't be replayed.
const CLOCK_SKEW: i64 = 300;

#[derive(Clone, Debug, db::FromRow)]
struct Connection {
    id: i64,
    tenant_id: i64,
    branch_id: i64,
    customer_id: i64,
    secret: String,
    timezone: String,
}

/// The text a request signs.
pub fn signed_text(timestamp: i64, method: &str, path: &str, body: &[u8]) -> Vec<u8> {
    let mut text = format!("{timestamp}.{method}.{path}.").into_bytes();
    text.extend_from_slice(body);

    text
}

/// The connection that signed the request, or a 401 that doesn't say what was wrong.
async fn authenticate(headers: &HeaderMap, method: &Method, uri: &Uri, body: &[u8]) -> laravel::Result<Connection> {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    };
    let (key, status) = (header("x-integration-key"), IntegrationStatus::Active);
    let connection = db::query!(
        "SELECT i.id, i.tenant_id, i.branch_id, i.customer_id, i.secret, t.timezone
         FROM integrations i
         JOIN tenants t ON t.id = i.tenant_id
         JOIN branches b ON b.id = i.branch_id
         WHERE i.key_id = {key} AND i.status = {status} AND t.status = 'active' AND b.status = 'active'"
    )
    .select_one_as::<Connection>()
    .await?
    .or_abort(401)?;
    let timestamp: i64 = header("x-timestamp").parse().unwrap_or(0);
    laravel::abort_unless(
        (laravel::now().timestamp().as_second() - timestamp).abs() <= CLOCK_SKEW,
        401,
    )?;
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    let text = signed_text(timestamp, method.as_str(), path, body);
    let secret = crypt::decrypt_string(&connection.secret)?;
    laravel::abort_unless(signature::is_signed(&secret, &text, header("x-signature"))?, 401)?;

    Ok(connection)
}

#[derive(Deserialize)]
struct Message {
    event_id: String,
    #[serde(rename = "type")]
    kind: String,
    data: Value,
}

/// Takes one message. The same one again gets the first answer and changes nothing.
pub async fn receive(
    method: Method,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> laravel::Result<Json<Value>> {
    let connection = authenticate(&headers, &method, &uri, &body).await?;
    let Ok(message) = serde_json::from_slice::<Message>(&body) else {
        laravel::abort!(422, "This message can't be read.")
    };
    check_text(&message.event_id, 100)?;
    let (tenant_id, sha256) = (connection.tenant_id, signature::sha256(&body));

    let result = db::transaction(async |_| {
        let now = laravel::now();
        let recorded = db::query!(
            "INSERT INTO integration_events (tenant_id, integration_id, event_id, type, sha256, created_at)
             VALUES ({tenant_id}, {connection.id}, {message.event_id}, {message.kind}, {sha256}, {now})"
        )
        .insert()
        .await;
        match recorded {
            // A second delivery waits here until the first one ends...
            Err(error) if db::is_unique_violation(&error) => {
                let (first, result) = db::query!(
                    "SELECT sha256, result FROM integration_events
                     WHERE integration_id = {connection.id} AND event_id = {message.event_id} FOR SHARE"
                )
                .select_one_as::<(String, Option<Value>)>()
                .await?
                .or_abort(409)?;
                if first != sha256 {
                    laravel::abort!(409, "Another message already has this event ID.");
                }

                return result.or_abort(409);
            }
            other => other?,
        };

        let data = message.data.clone();
        let result = match message.kind.as_str() {
            "encounter.opened" => open(&connection, parse(data)?).await,
            "encounter.updated" => update(&connection, parse(data)?).await,
            "encounter.discharged" => discharge(&connection, parse(data)?).await,
            "order.placed" => place_order(&connection, parse(data)?).await,
            "order.cancelled" => cancel_order(&connection, parse(data)?).await,
            _ => laravel::abort!(422, "This type of message isn't known."),
        }?;
        db::query!(
            "UPDATE integration_events SET result = {result}
             WHERE integration_id = {connection.id} AND event_id = {message.event_id}"
        )
        .update()
        .await?;
        audit::record(
            audit::Event::new("integration.received", Some(tenant_id), None)
                .branch(connection.branch_id)
                .target("integration", connection.id)
                .details(json!({ "type": message.kind, "event_id": message.event_id })),
        )
        .await?;

        Ok(result)
    })
    .await?;

    Ok(Json(json!({ "data": result })))
}

fn parse<T: DeserializeOwned>(data: Value) -> laravel::Result<T> {
    serde_json::from_value(data).map_err(|error| {
        // Only a missing field is named: other errors quote the value, which may be a patient's...
        let error = error.to_string();
        let field = error
            .strip_prefix("missing field `")
            .and_then(|rest| rest.split('`').next());
        let field = field.unwrap_or("data");
        laravel::abort_with(422, format!("The message lacks a valid `{field}`."))
    })
}

fn check_text(text: &str, longest: usize) -> laravel::Result<()> {
    if text.trim().is_empty() || text.chars().count() > longest {
        return Err(laravel::abort_with(
            422,
            format!("A text must have 1 to {longest} characters."),
        ));
    }

    Ok(())
}

#[derive(Deserialize)]
struct Opened {
    encounter_id: String,
    kind: EncounterKind,
    patient_id: String,
    patient_name: String,
    ward: Option<String>,
}

async fn open(connection: &Connection, opened: Opened) -> laravel::Result<Value> {
    for (text, longest) in [
        (&opened.encounter_id, 100),
        (&opened.patient_id, 100),
        (&opened.patient_name, 255),
    ] {
        check_text(text, longest)?;
    }
    if let Some(ward) = &opened.ward {
        check_text(ward, 100)?;
    }
    let (now, status) = (laravel::now(), EncounterStatus::Open);
    let inserted = db::query!(
        "INSERT INTO encounters (tenant_id, branch_id, integration_id, external_id, kind, patient_external_id,
             patient_name, ward, status, opened_at, updated_at)
         VALUES ({connection.tenant_id}, {connection.branch_id}, {connection.id}, {opened.encounter_id}, {opened.kind},
             {opened.patient_id}, {opened.patient_name}, {opened.ward}, {status}, {now}, {now})"
    )
    .insert()
    .await;
    match inserted {
        Err(error) if db::is_unique_violation(&error) => {
            laravel::abort!(
                409,
                "This encounter is already open. Send `encounter.updated` to change it."
            )
        }
        other => other?,
    };

    Ok(json!({ "encounter_id": opened.encounter_id, "status": status }))
}

/// Locks an encounter of this connection.
async fn lock(connection: &Connection, external_id: &str) -> laravel::Result<(i64, EncounterStatus)> {
    let found = db::query!(
        "SELECT id, status FROM encounters
         WHERE integration_id = {connection.id} AND external_id = {external_id} FOR UPDATE"
    )
    .select_one_as::<(i64, EncounterStatus)>()
    .await?;

    match found {
        Some(encounter) => Ok(encounter),
        None => laravel::abort!(409, "This encounter isn't known yet. Send `encounter.opened` first."),
    }
}

async fn lock_open(connection: &Connection, external_id: &str) -> laravel::Result<i64> {
    let (id, status) = lock(connection, external_id).await?;
    if status == EncounterStatus::Discharged {
        laravel::abort!(409, "This patient was discharged.");
    }

    Ok(id)
}

#[derive(Deserialize)]
struct Updated {
    encounter_id: String,
    patient_name: String,
    ward: Option<String>,
}

async fn update(connection: &Connection, updated: Updated) -> laravel::Result<Value> {
    check_text(&updated.patient_name, 255)?;
    if let Some(ward) = &updated.ward {
        check_text(ward, 100)?;
    }
    let (id, now) = (lock_open(connection, &updated.encounter_id).await?, laravel::now());
    db::query!(
        "UPDATE encounters SET patient_name = {updated.patient_name}, ward = {updated.ward}, updated_at = {now}
         WHERE id = {id}"
    )
    .update()
    .await?;

    Ok(json!({ "encounter_id": updated.encounter_id, "status": EncounterStatus::Open }))
}

#[derive(Deserialize)]
struct Named {
    encounter_id: String,
}

/// Ends the dispensing and answers what the hospital's account was charged for the visit.
async fn discharge(connection: &Connection, named: Named) -> laravel::Result<Value> {
    let (id, status) = lock(connection, &named.encounter_id).await?;
    let (now, discharged) = (laravel::now(), EncounterStatus::Discharged);
    if status == EncounterStatus::Open {
        db::query!(
            "UPDATE encounters SET status = {discharged}, discharged_at = {now}, updated_at = {now} WHERE id = {id}"
        )
        .update()
        .await?;
    }
    let (tenant_id, customer_id) = (connection.tenant_id, connection.customer_id);
    let (charged, returned) = db::query!(
        "SELECT COALESCE((SELECT SUM(total) FROM sales WHERE tenant_id = {tenant_id} AND encounter_id = {id}
                          AND customer_id = {customer_id}), 0),
             COALESCE((SELECT SUM(r.total) FROM sale_returns r JOIN sales s ON s.id = r.sale_id
                       WHERE s.tenant_id = {tenant_id} AND s.encounter_id = {id} AND s.customer_id = {customer_id}), 0)"
    )
    .select_one_as::<(Decimal, Decimal)>()
    .await?
    .or_abort(500)?;

    Ok(json!({
        "encounter_id": named.encounter_id, "status": discharged, "charged": charged, "returned": returned,
        "net": &charged - &returned,
    }))
}

#[derive(Deserialize)]
struct Order {
    encounter_id: String,
    order_id: String,
    prescriber_name: String,
    prescriber_registration: Option<String>,
    patient_address: Option<String>,
    issued_on: Date,
    items: Vec<OrderItem>,
}

#[derive(Deserialize)]
struct OrderItem {
    /// The hospital's code of the medicine.
    code: String,
    /// Base units, such as tablets.
    quantity: i64,
    dosage: Option<String>,
}

/// Turns an order into a prescription that a pharmacist still has to verify.
async fn place_order(connection: &Connection, order: Order) -> laravel::Result<Value> {
    check_text(&order.order_id, 100)?;
    check_text(&order.prescriber_name, 255)?;
    for (text, longest) in [(&order.prescriber_registration, 100), (&order.patient_address, 500)] {
        if let Some(text) = text {
            check_text(text, longest)?;
        }
    }
    let today = laravel::now().in_tz(&connection.timezone)?.date();
    if order.items.is_empty() || order.items.len() > 50 || order.issued_on > today {
        laravel::abort!(422, "An order has 1 to 50 medicines and no date in the future.");
    }
    let encounter_id = lock_open(connection, &order.encounter_id).await?;
    let (tenant_id, branch_id) = (connection.tenant_id, connection.branch_id);

    let mut items: Vec<(i64, &OrderItem)> = Vec::new();
    for item in &order.items {
        check_text(&item.code, 100)?;
        if let Some(dosage) = &item.dosage {
            check_text(dosage, 255)?;
        }
        if !(1..=1_000_000).contains(&item.quantity) {
            laravel::abort!(422, "A quantity must be 1 to 1,000,000.");
        }
        let medicine_id = db::query!(
            "SELECT medicine_id FROM integration_medicines
             WHERE integration_id = {connection.id} AND code = {item.code}"
        )
        .scalar::<i64>()
        .await?;
        let Some(medicine_id) = medicine_id else {
            return Err(laravel::abort_with(
                422,
                format!("The pharmacy hasn't mapped the code `{}` to a medicine.", item.code),
            ));
        };
        if items.iter().any(|(id, _)| *id == medicine_id) {
            laravel::abort!(422, "List each medicine once.");
        }
        items.push((medicine_id, item));
    }

    let number = sequences::next(tenant_id, branch_id, "RX", today).await?;
    let (status, now) = (PrescriptionStatus::Recorded, laravel::now());
    let (patient_name,) = db::query!("SELECT patient_name FROM encounters WHERE id = {encounter_id}")
        .select_one_as::<(String,)>()
        .await?
        .or_abort(500)?;
    let id = db::query!(
        "INSERT INTO prescriptions (tenant_id, branch_id, encounter_id, external_id, number, status, patient_name,
             patient_address, prescriber_name, prescriber_registration, issued_on, created_at, updated_at)
         VALUES ({tenant_id}, {branch_id}, {encounter_id}, {order.order_id}, {number}, {status}, {patient_name},
             {order.patient_address}, {order.prescriber_name}, {order.prescriber_registration}, {order.issued_on},
             {now}, {now})"
    )
    .insert_returning_id()
    .await;
    let id = match id {
        Err(error) if db::is_unique_violation(&error) => {
            laravel::abort!(409, "This order exists already. Cancel it and place another one.")
        }
        other => other?.or_abort(500)?,
    };
    for (medicine_id, item) in items {
        db::query!(
            "INSERT INTO prescription_items (tenant_id, prescription_id, medicine_id, quantity, dispensed, dosage)
             VALUES ({tenant_id}, {id}, {medicine_id}, {item.quantity}, 0, {item.dosage})"
        )
        .insert()
        .await?;
    }

    Ok(json!({ "order_id": order.order_id, "number": number, "status": status }))
}

#[derive(Deserialize)]
struct Cancelled {
    encounter_id: String,
    order_id: String,
}

/// Stops further dispensing. What was dispensed before stays charged until it comes back.
async fn cancel_order(connection: &Connection, cancelled: Cancelled) -> laravel::Result<Value> {
    let (encounter_id, _) = lock(connection, &cancelled.encounter_id).await?;
    let (rejected, now) = (PrescriptionStatus::Rejected, laravel::now());
    let id = db::query!(
        "SELECT id FROM prescriptions
         WHERE encounter_id = {encounter_id} AND external_id = {cancelled.order_id} FOR UPDATE"
    )
    .scalar::<i64>()
    .await?;
    let Some(id) = id else {
        laravel::abort!(409, "This order isn't known.")
    };
    db::query!("UPDATE prescriptions SET status = {rejected}, updated_at = {now} WHERE id = {id}")
        .update()
        .await?;
    let dispensed = db::query!(
        "SELECT CAST(COALESCE(SUM(dispensed), 0) AS SIGNED) FROM prescription_items WHERE prescription_id = {id}"
    )
    .scalar::<i64>()
    .await?;

    Ok(json!({ "order_id": cancelled.order_id, "status": rejected, "dispensed": dispensed }))
}

#[laravel::query]
pub struct After {
    /// The last number the hospital has.
    after: Option<i64>,
}

#[derive(Serialize, db::FromRow)]
struct Sent {
    sequence: i64,
    r#type: String,
    payload: Value,
    created_at: Timestamp,
}

/// The charges and reversals after a number, oldest first.
pub async fn feed(
    method: Method,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    Query(query): Query<After>,
) -> laravel::Result<Json<Value>> {
    let connection = authenticate(&headers, &method, &uri, b"").await?;
    let after = query.after.unwrap_or(0);
    let rows = db::query!(
        "SELECT sequence, type, payload, created_at FROM integration_outbox
         WHERE integration_id = {connection.id} AND sequence > {after} ORDER BY sequence LIMIT 100"
    )
    .select_as::<Sent>()
    .await?;

    Ok(Json(json!({ "data": rows })))
}
