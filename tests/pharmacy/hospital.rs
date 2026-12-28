//! The contract with a hospital's system, spoken by a synthetic one. No real HMIS took part.
use app::modules::accounting::{self, Account};
use app::modules::hmis::service::signed_text;
use app::modules::inventory::{Bucket, reconcile};
use app::modules::users::User;
use app::shared::signature::sign;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{db, task};
use serde_json::Value;

use crate::money::account;
use crate::support::tenant;
use crate::world::{World, id, medicine};

const EVENTS: &str = "/api/v1/integrations/hmis/events";

/// A hospital with its key, as its system would hold them.
struct Hospital {
    id: i64,
    key: String,
    secret: String,
}

impl Hospital {
    async fn connect(app: &Application, world: &World) -> Self {
        let made = app
            .post("/api/v1/integrations")
            .acting_as(&world.asha.admin)
            .json(json!({ "name": "City Hospital" }))
            .await;
        made.assert_created();
        let body = made.json();

        Self {
            id: id(&made),
            key: body["data"]["key_id"].as_str().unwrap().to_owned(),
            secret: body["data"]["secret"].as_str().unwrap().to_owned(),
        }
    }

    async fn send(&self, app: &Application, event_id: &str, kind: &str, data: Value) -> TestResponse {
        let body = json!({ "event_id": event_id, "type": kind, "data": data }).to_string();
        let now = laravel::now().timestamp().as_second();
        let signature = sign(&self.secret, &signed_text(now, "POST", EVENTS, body.as_bytes())).unwrap();

        self.post(app, now, &signature, body).await
    }

    async fn post(&self, app: &Application, timestamp: i64, signature: &str, body: String) -> TestResponse {
        app.post(EVENTS)
            .header("x-integration-key", self.key.as_str())
            .header("x-timestamp", timestamp.to_string())
            .header("x-signature", signature)
            .header("content-type", "application/json")
            .body(body)
            .await
    }

    async fn feed(&self, app: &Application, after: i64) -> Vec<Value> {
        let path = format!("/api/v1/integrations/hmis/feed?after={after}");
        let now = laravel::now().timestamp().as_second();
        let signature = sign(&self.secret, &signed_text(now, "GET", &path, b"")).unwrap();
        let feed = app
            .get(&path)
            .header("x-integration-key", self.key.as_str())
            .header("x-timestamp", now.to_string())
            .header("x-signature", signature)
            .await;
        feed.assert_ok();

        feed.json()["data"].as_array().unwrap().clone()
    }

    async fn admit(&self, app: &Application, encounter: &str, kind: &str) {
        let data = json!({
            "encounter_id": encounter, "kind": kind, "patient_id": "P-1", "patient_name": "Synthetic Patient",
            "ward": "Ward 3",
        });
        self.send(app, &format!("open-{encounter}"), "encounter.opened", data)
            .await
            .assert_ok();
    }
}

fn order(encounter: &str, order_id: &str, code: &str, quantity: i64) -> Value {
    json!({
        "encounter_id": encounter, "order_id": order_id, "prescriber_name": "Dr Test",
        "prescriber_registration": "REG-1", "issued_on": "2026-01-02",
        "items": [{ "code": code, "quantity": quantity, "dosage": "1-0-1" }],
    })
}

/// A connected hospital, credit for it, and 100 tablets of a scheduled medicine it calls `H-RX`.
async fn ready(app: &Application, world: &World) -> laravel::Result<(Hospital, i64, i64)> {
    let hospital = Hospital::connect(app, world).await;
    let mut body = medicine("RX");
    body["classification"] = json!("schedule_h");
    body["prescription_required"] = json!(true);
    let medicine_id = world.add(app, body).await;
    let batch = world.batch(app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 100).await?;
    map(app, &world.pharmacist, hospital.id, "H-RX", json!(medicine_id))
        .await
        .assert_no_content();
    let customer_id = db::query!("SELECT customer_id FROM integrations WHERE id = {hospital.id}")
        .scalar::<i64>()
        .await?
        .unwrap();

    Ok((hospital, medicine_id, customer_id))
}

async fn allow_credit(app: &Application, world: &World, customer_id: i64) {
    app.put(format!("/api/v1/customers/{customer_id}"))
        .acting_as(&world.accountant)
        .json(json!({ "name": "City Hospital", "credit_limit": "10000", "status": "active" }))
        .await
        .assert_no_content();
}

async fn map(app: &Application, user: &User, hospital: i64, code: &str, medicine_id: Value) -> TestResponse {
    app.put(format!("/api/v1/integrations/{hospital}/medicines"))
        .acting_as(user)
        .json(json!({ "code": code, "medicine_id": medicine_id }))
        .await
}

async fn verify(app: &Application, world: &World, order_id: &str) -> laravel::Result<i64> {
    let id = db::query!("SELECT id FROM prescriptions WHERE external_id = {order_id}")
        .scalar::<i64>()
        .await?
        .unwrap();
    app.post(format!("/api/v1/prescriptions/{id}/decision"))
        .acting_as(&world.pharmacist)
        .json(json!({ "verify": true }))
        .await
        .assert_no_content();

    Ok(id)
}

/// Dispenses strips at 50.00 each on an order.
async fn dispense(
    app: &Application,
    world: &World,
    key: &str,
    (medicine_id, prescription_id): (i64, i64),
    strips: i64,
    (customer_id, payments): (Option<i64>, Value),
) -> laravel::Result<TestResponse> {
    let body = json!({
        "items": [{ "medicine_id": medicine_id, "unit_id": world.unit(medicine_id, "strip").await?, "quantity": strips }],
        "prescription_id": prescription_id, "customer_id": customer_id, "expected_total": format!("{}.00", strips * 50),
        "payments": payments,
    });

    Ok(world.send(app, &world.pharmacist, "/sales", key, body).await)
}

#[laravel::test]
async fn an_inpatient_order_is_dispensed_and_charged_once(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-10T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (hospital, medicine_id, customer_id) = ready(&app, &world).await?;

    // Messages can arrive too early, and then again later...
    let early = hospital
        .send(&app, "order-1", "order.placed", order("E-1", "O-1", "H-RX", 40))
        .await;
    early.assert_conflict();
    hospital.admit(&app, "E-1", "ipd").await;
    let placed = hospital
        .send(&app, "order-1", "order.placed", order("E-1", "O-1", "H-RX", 40))
        .await;
    placed.assert_ok().assert_json_path("data.status", json!("recorded"));
    let again = hospital
        .send(&app, "order-1", "order.placed", order("E-1", "O-1", "H-RX", 40))
        .await;
    assert_eq!(again.json(), placed.json());
    // The same ID with other contents, and the same order with another ID, are refused...
    for (event, quantity) in [("order-1", 90), ("order-2", 40)] {
        hospital
            .send(&app, event, "order.placed", order("E-1", "O-1", "H-RX", quantity))
            .await
            .assert_conflict();
    }
    app.assert_database_count("prescriptions", 1).await;
    hospital
        .send(&app, "order-3", "order.placed", order("E-1", "O-3", "UNKNOWN", 1))
        .await
        .assert_unprocessable();

    let paper = db::query!("SELECT id FROM prescriptions")
        .scalar::<i64>()
        .await?
        .unwrap();
    let line = (medicine_id, paper);
    let account_of = (Some(customer_id), json!([]));
    // Not verified, then without credit, then as if the patient paid at the counter...
    dispense(&app, &world, "a", line, 2, account_of.clone())
        .await?
        .assert_not_found();
    verify(&app, &world, "O-1").await?;
    dispense(&app, &world, "b", line, 2, account_of.clone())
        .await?
        .assert_conflict();
    allow_credit(&app, &world, customer_id).await;
    let cash = json!([{ "mode": "cash", "amount": "100.00" }]);
    for payer in [(None, cash.clone()), (Some(customer_id), cash.clone())] {
        dispense(&app, &world, "c", line, 2, payer).await?.assert_conflict();
    }

    let sold = dispense(&app, &world, "d", line, 2, account_of.clone()).await?;
    sold.assert_created();
    let repeated = dispense(&app, &world, "d", line, 2, account_of.clone()).await?;
    assert_eq!(id(&repeated), id(&sold));
    dispense(&app, &world, "e", line, 3, account_of.clone())
        .await?
        .assert_conflict();
    let feed = hospital.feed(&app, 0).await;
    assert_eq!(feed.len(), 1);
    assert_eq!(feed[0]["sequence"], 1);
    assert_eq!(feed[0]["type"], "charge.posted");
    let charge = &feed[0]["payload"];
    assert_eq!(charge["number"], sold.json()["data"]["number"]);
    assert_eq!(
        (&charge["bill_to"], &charge["order_id"], &charge["trial"]),
        (&json!("hospital"), &json!("O-1"), &json!(true))
    );
    assert_eq!(charge["items"][0]["code"], "H-RX");
    assert_eq!(charge["items"][0]["quantity"], 20);

    let back = json!({
        "reason": "stopped",
        "lines": [{ "sale_item_id": sold.json()["data"]["items"][0]["id"], "quantity": 10, "bucket": "quarantine" }],
    });
    let path = format!("/sales/{}/returns", id(&sold));
    world
        .send(&app, &world.manager, &path, "back", back)
        .await
        .assert_created();
    let feed = hospital.feed(&app, 1).await;
    assert_eq!(
        (feed.len(), &feed[0]["type"], &feed[0]["sequence"]),
        (1, &json!("charge.reversed"), &json!(2))
    );
    assert_eq!(feed[0]["payload"]["charge_number"], sold.json()["data"]["number"]);

    for event in ["bye", "bye", "bye-again"] {
        let gone = hospital
            .send(&app, event, "encounter.discharged", json!({ "encounter_id": "E-1" }))
            .await;
        gone.assert_ok();
        let net: laravel::numeric::Decimal = gone.json()["data"]["net"].as_str().unwrap().parse()?;
        assert_eq!(net, "50".parse()?);
    }
    dispense(&app, &world, "late", line, 1, account_of)
        .await?
        .assert_conflict();
    assert_eq!(account(&world, Account::Receivable).await?, "50".parse()?);
    assert_eq!(reconcile(world.tenant_id()).await?, []);
    assert!(accounting::unbalanced(world.tenant_id()).await?.is_empty());

    // Nothing about the patient is in the trail...
    let trail = db::query!("SELECT CAST(details AS CHAR) FROM audit_events")
        .select_as::<String>()
        .await?
        .join(" ");
    assert!(!trail.contains("Synthetic Patient") && !trail.contains("P-1"));

    Ok(())
}

#[laravel::test]
async fn an_outpatient_pays_or_the_hospital_does(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-10T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (hospital, medicine_id, customer_id) = ready(&app, &world).await?;
    allow_credit(&app, &world, customer_id).await;
    hospital.admit(&app, "E-2", "opd").await;
    hospital
        .send(&app, "o", "order.placed", order("E-2", "O-2", "H-RX", 20))
        .await
        .assert_ok();
    let paper = verify(&app, &world, "O-2").await?;
    let cash = json!([{ "mode": "cash", "amount": "50.00" }]);
    dispense(&app, &world, "pays", (medicine_id, paper), 1, (None, cash))
        .await?
        .assert_created();
    dispense(
        &app,
        &world,
        "bills",
        (medicine_id, paper),
        1,
        (Some(customer_id), json!([])),
    )
    .await?
    .assert_created();
    let payers: Vec<_> = hospital
        .feed(&app, 0)
        .await
        .iter()
        .map(|sent| sent["payload"]["bill_to"].clone())
        .collect();
    assert_eq!(payers, ["patient", "hospital"]);

    // Another medicine isn't on the order, and a cancelled order gives nothing...
    hospital
        .send(&app, "o4", "order.placed", order("E-2", "O-4", "H-RX", 20))
        .await
        .assert_ok();
    let paper = verify(&app, &world, "O-4").await?;
    let other = world.medicine(&app, "OTC").await;
    let batch = world.batch(&app, other, "B2", "12/2030").await;
    world.stock(other, batch, Bucket::Saleable, 100).await?;
    let on_account = (Some(customer_id), json!([]));
    dispense(&app, &world, "other", (other, paper), 1, on_account.clone())
        .await?
        .assert_conflict();
    hospital
        .send(
            &app,
            "no",
            "order.cancelled",
            json!({ "encounter_id": "E-2", "order_id": "O-4" }),
        )
        .await
        .assert_ok()
        .assert_json_path("data.dispensed", json!(0));
    dispense(&app, &world, "cancelled", (medicine_id, paper), 1, on_account)
        .await?
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn only_a_signed_request_of_a_live_connection_is_heard(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-10T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    let (hospital, medicine_id, _) = ready(&app, &world).await?;
    let now = laravel::now().timestamp().as_second();
    let body = json!({ "event_id": "x", "type": "encounter.discharged", "data": { "encounter_id": "E" } }).to_string();
    let right = |at: i64, method: &str, path: &str| {
        sign(&hospital.secret, &signed_text(at, method, path, body.as_bytes())).unwrap()
    };
    for (at, signature) in [
        (now, String::new()),
        (now, sign("other", &signed_text(now, "POST", EVENTS, body.as_bytes()))?),
        (now, right(now, "GET", EVENTS)),
        (now, right(now, "POST", "/api/v1/integrations/hmis/feed")),
        (now + 1, right(now, "POST", EVENTS)),
        (now - 301, right(now - 301, "POST", EVENTS)),
    ] {
        hospital
            .post(&app, at, &signature, body.clone())
            .await
            .assert_unauthorized();
    }
    app.assert_database_empty("integration_events").await;
    let bad = hospital
        .send(
            &app,
            "bad",
            "encounter.opened",
            json!({ "encounter_id": "E", "kind": "Secret Name" }),
        )
        .await;
    bad.assert_unprocessable();
    assert!(!bad.text().contains("Secret Name"));

    // The secret is shown once and stored encrypted. People get it neither from the list nor the database...
    let stored = db::query!("SELECT secret FROM integrations")
        .scalar::<String>()
        .await?
        .unwrap();
    assert_ne!(stored, hospital.secret);
    let listed = app.get("/api/v1/integrations").acting_as(&world.asha.admin).await;
    assert!(!listed.text().contains("secret"));

    // An administrator connects, but only a pharmacist says what a code means...
    map(&app, &world.asha.admin, hospital.id, "Z", json!(medicine_id))
        .await
        .assert_forbidden();
    app.post("/api/v1/integrations")
        .acting_as(&world.pharmacist)
        .json(json!({ "name": "Mine" }))
        .await
        .assert_forbidden();
    hospital.admit(&app, "E-1", "ipd").await;
    app.get("/api/v1/encounters")
        .acting_as(&world.cashier)
        .await
        .assert_forbidden();
    let seen = app.get("/api/v1/encounters").acting_as(&world.pharmacist).await;
    assert_eq!(seen.json()["data"].as_array().unwrap().len(), 1);

    // Another branch, another pharmacy and another hospital see nothing of it...
    let second = world.asha.add_branch("SECOND").await?;
    let there = world.asha.member("Pharmacist", Some(&second)).await?.0;
    let birch = tenant("birch").await?;
    let stranger = birch.member("Pharmacist", None).await?.0;
    for user in [&there, &stranger] {
        let seen = app.get("/api/v1/encounters").acting_as(user).await;
        assert_eq!(seen.json()["data"], json!([]));
        map(&app, user, hospital.id, "Z", json!(medicine_id))
            .await
            .assert_not_found();
    }
    let rival = Hospital::connect(&app, &world).await;
    rival
        .send(&app, "bye", "encounter.discharged", json!({ "encounter_id": "E-1" }))
        .await
        .assert_conflict();
    assert!(rival.feed(&app, 0).await.is_empty());

    app.post(format!("/api/v1/integrations/{}/revocation", hospital.id))
        .acting_as(&world.asha.admin)
        .await
        .assert_no_content();
    hospital
        .send(&app, "bye", "encounter.discharged", json!({ "encounter_id": "E-1" }))
        .await
        .assert_unauthorized();

    Ok(())
}

fn race_app() -> Application {
    app::testing::committed(app::testing::configure(), "hospital_race").create()
}

#[laravel::test(app = race_app)]
async fn a_message_delivered_six_times_at_once_makes_one_order(app: Application) -> laravel::Result<()> {
    app.command("migrate:fresh --force").await.assert_successful();
    let world = World::new("asha").await?;
    let (hospital, medicine_id, customer_id) = ready(&app, &world).await?;
    allow_credit(&app, &world, customer_id).await;
    hospital.admit(&app, "E-1", "ipd").await;
    let statuses = task::map(1..=6, 6, async |_: i64| {
        let sent = hospital
            .send(&app, "same", "order.placed", order("E-1", "O-1", "H-RX", 100))
            .await;
        Ok::<_, laravel::Error>(sent.status().as_u16())
    })
    .await?;
    assert_eq!(statuses, [200; 6]);
    app.assert_database_count("prescriptions", 1).await;

    // Sales and a discharge at once: whatever comes after the discharge is refused, and no number is missing...
    let paper = verify(&app, &world, "O-1").await?;
    let results = task::map(1..=6, 6, async |turn: i64| {
        if turn == 4 {
            let gone = hospital
                .send(&app, "bye", "encounter.discharged", json!({ "encounter_id": "E-1" }))
                .await;
            return Ok::<_, laravel::Error>(gone.status().as_u16());
        }
        let line = (medicine_id, paper);
        let sold = dispense(
            &app,
            &world,
            &format!("t{turn}"),
            line,
            1,
            (Some(customer_id), json!([])),
        )
        .await?;
        Ok(sold.status().as_u16())
    })
    .await?;
    assert_eq!(results[3], 200, "{results:?}");
    assert!(
        results.iter().all(|status| [200, 201, 409].contains(status)),
        "{results:?}"
    );
    let sold = results.iter().filter(|&&status| status == 201).count();
    let numbers: Vec<_> = hospital
        .feed(&app, 0)
        .await
        .iter()
        .map(|sent| sent["sequence"].as_u64().unwrap() as usize)
        .collect();
    assert_eq!(numbers, (1..=sold).collect::<Vec<_>>());
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

#[laravel::test]
async fn a_ward_gets_stock_from_someone_else_and_returns_the_rest(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let nurse = world.asha.member("Ward staff", Some(&world.asha.branch)).await?.0;
    let medicine_id = world.medicine(&app, "PARA").await;
    let mut early = world.batch(&app, medicine_id, "LATE", "12/2031").await;
    world.stock(medicine_id, early, Bucket::Saleable, 50).await?;
    early = world.batch(&app, medicine_id, "EARLY", "12/2030").await;
    world.stock(medicine_id, early, Bucket::Saleable, 30).await?;
    let mut scheduled = medicine("RX");
    scheduled["classification"] = json!("schedule_h");
    scheduled["prescription_required"] = json!(true);
    let scheduled = world.add(&app, scheduled).await;

    let ward = app
        .post("/api/v1/wards")
        .acting_as(&world.keeper)
        .json(json!({ "name": "Ward 3", "status": "active" }))
        .await;
    ward.assert_created();
    let ask = |medicine_id: i64, quantity: i64| {
        json!({
            "ward_id": id(&ward), "notes": null, "items": [{ "medicine_id": medicine_id, "quantity": quantity }],
        })
    };
    world
        .send(&app, &nurse, "/ward-requests", "rx", ask(scheduled, 1))
        .await
        .assert_unprocessable();
    world
        .send(&app, &world.cashier, "/ward-requests", "no", ask(medicine_id, 1))
        .await
        .assert_forbidden();
    let asked = world
        .send(&app, &nurse, "/ward-requests", "one", ask(medicine_id, 40))
        .await;
    asked.assert_created();
    let again = world
        .send(&app, &nurse, "/ward-requests", "one", ask(medicine_id, 40))
        .await;
    assert_eq!(id(&again), id(&asked));

    let item = app.get("/api/v1/ward-requests").acting_as(&nurse).await.json()["data"][0]["items"][0]["id"].clone();
    let decide = async |user: &User, quantity: i64| {
        app.post(format!("/api/v1/ward-requests/{}/decision", id(&asked)))
            .acting_as(user)
            .json(json!({ "lines": [{ "item_id": item, "quantity": quantity }], "reason": null }))
            .await
    };
    decide(&nurse, 40).await.assert_forbidden();
    decide(&world.keeper, 41).await.assert_unprocessable();
    decide(&world.keeper, 40).await.assert_no_content();
    decide(&world.keeper, 40).await.assert_conflict();
    assert_eq!(world.on_hand(&world.asha.branch, early, Bucket::Saleable).await?, 0);
    assert_eq!(account(&world, Account::WardConsumption).await?, "100".parse()?);

    let shown = app.get("/api/v1/ward-requests").acting_as(&nurse).await.json();
    let first = shown["data"][0]["issued"][0].clone();
    assert_eq!((&first["batch_no"], &first["quantity"]), (&json!("EARLY"), &json!(30)));
    let back = |quantity: i64, bucket: &str| json!({ "movement_id": first["id"], "quantity": quantity, "bucket": bucket, "reason": "unused" });
    let path = format!("/ward-requests/{}/returns", id(&asked));
    world
        .send(&app, &world.keeper, &path, "s", back(1, "saleable"))
        .await
        .assert_unprocessable();
    for _ in 0..2 {
        world
            .send(&app, &world.keeper, &path, "r", back(20, "quarantine"))
            .await
            .assert_created();
    }
    world
        .send(&app, &world.keeper, &path, "more", back(11, "quarantine"))
        .await
        .assert_conflict();
    assert_eq!(world.on_hand(&world.asha.branch, early, Bucket::Quarantine).await?, 20);
    assert_eq!(account(&world, Account::WardConsumption).await?, "50".parse()?);
    let used = app
        .get("/api/v1/reports/ward_consumption?from=2026-01-01&to=2026-12-31")
        .acting_as(&world.accountant)
        .await;
    used.assert_ok()
        .assert_json_path("data.0.issued", json!(40))
        .assert_json_path("data.0.returned", json!(20))
        .assert_json_path("data.0.value", json!("50.0000"));
    assert_eq!(reconcile(world.tenant_id()).await?, []);
    assert!(accounting::unbalanced(world.tenant_id()).await?.is_empty());

    Ok(())
}
