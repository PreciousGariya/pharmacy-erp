use app::modules::accounting;
use app::modules::inventory::{Bucket, reconcile};
use app::modules::users::User;
use laravel::http::client::Attachment;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{db, storage};
use serde_json::Value;

use crate::purchases::received;
use crate::world::{World, id, medicine, only_id};

async fn owner(world: &World) -> laravel::Result<User> {
    Ok(world.asha.member("Compliance owner", Some(&world.asha.branch)).await?.0)
}

async fn post(app: &Application, user: &User, path: &str, body: Value) -> TestResponse {
    app.post(format!("/api/v1{path}")).acting_as(user).json(body).await
}

/// Signs every area and records a licence, as a compliance owner would. Returns the licence.
async fn go_live(app: &Application, owner: &User) -> i64 {
    let shown = app.get("/api/v1/compliance").acting_as(owner).await;
    shown.assert_ok().assert_json_path("data.live", json!(false));
    for area in shown.json()["data"]["areas"].as_array().unwrap() {
        let signoff = json!({
            "area": area, "reference": "Synthetic text, version 1", "jurisdiction": "Test state",
            "interpretation": "Synthetic", "effective_from": "2026-01-01", "review_on": "2099-01-01",
            "credential": "Test pharmacist",
        });
        post(app, owner, "/compliance/signoffs", signoff).await.assert_created();
    }
    let licence =
        json!({ "kind": "Retail", "number": "TEST-1", "valid_from": "2026-01-01", "valid_until": "2099-01-01" });

    id(&post(app, owner, "/compliance/licences", licence).await)
}

/// A Schedule H1 medicine with stock, and a verified prescription for 50 tablets of it.
async fn prescribed(world: &World, app: &Application) -> laravel::Result<(i64, i64)> {
    let mut body = medicine("RX");
    body["classification"] = json!("schedule_h1");
    body["prescription_required"] = json!(true);
    let medicine_id = world.add(app, body).await;
    let batch = world.batch(app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 100).await?;

    Ok((
        medicine_id,
        prescription(world, app, "one", medicine_id, json!(null)).await,
    ))
}

async fn prescription(world: &World, app: &Application, key: &str, medicine_id: i64, address: Value) -> i64 {
    let body = json!({
        "patient_name": "Synthetic Patient", "patient_address": address, "prescriber_name": "Dr Test",
        "prescriber_registration": "REG-1", "issued_on": "2026-01-02",
        "items": [{ "medicine_id": medicine_id, "quantity": 50 }],
    });
    let recorded = world.send(app, &world.pharmacist, "/prescriptions", key, body).await;
    recorded.assert_created();
    let id = id(&recorded);
    post(
        app,
        &world.pharmacist,
        &format!("/prescriptions/{id}/decision"),
        json!({ "verify": true }),
    )
    .await
    .assert_no_content();

    id
}

async fn dispense(
    world: &World,
    app: &Application,
    key: &str,
    medicine_id: i64,
    prescription: i64,
) -> laravel::Result<TestResponse> {
    let body = json!({
        "items": [{ "medicine_id": medicine_id, "unit_id": world.unit(medicine_id, "strip").await?, "quantity": 1 }],
        "prescription_id": prescription, "expected_total": "50.00",
        "payments": [{ "mode": "cash", "amount": "50.00" }],
    });

    Ok(world.send(app, &world.pharmacist, "/sales", key, body).await)
}

#[laravel::test]
async fn a_signed_off_branch_dispenses_by_its_own_rules_and_only_with_a_licence(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    app.travel_to("2026-01-10T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let owner = owner(&world).await?;
    let (medicine_id, paper) = prescribed(&world, &app).await?;
    let refused = async |key: &str, paper: i64, why: &str| -> laravel::Result<()> {
        let refused = dispense(&world, &app, key, medicine_id, paper).await?;
        refused.assert_conflict();
        let message = refused.json()["message"].as_str().unwrap().to_owned();
        assert!(message.contains(why), "{message}");
        Ok(())
    };

    // On trial the prescription is enough, and the receipt says so...
    dispense(&world, &app, "trial", medicine_id, paper)
        .await?
        .assert_created()
        .assert_json_path("data.seller.live", json!(false));

    // Only the compliance owner signs. Once live, a class without rules isn't sold...
    let signoff = json!({
        "area": "tax", "reference": "x", "jurisdiction": "x", "interpretation": "x", "effective_from": "2026-01-01",
        "review_on": "2099-01-01", "credential": "x",
    });
    for user in [&world.pharmacist, &world.manager, &world.asha.admin] {
        post(&app, user, "/compliance/signoffs", signoff.clone())
            .await
            .assert_forbidden();
    }
    let licence = go_live(&app, &owner).await;
    refused("unset", paper, "rules for this class").await?;

    let rule = async |changes: Value| {
        let mut rule = json!({
            "classification": "schedule_h1", "allowed": true, "needs_registration": true, "needs_address": false,
            "needs_scan": false, "valid_days": 30, "reference": "Synthetic", "effective_from": "2026-01-10",
        });
        for (key, value) in changes.as_object().unwrap() {
            rule[key] = value.clone();
        }
        post(&app, &owner, "/compliance/policies", rule).await
    };
    rule(json!({ "effective_from": "2026-01-09" }))
        .await
        .assert_unprocessable();
    rule(json!({ "classification": "over_the_counter" }))
        .await
        .assert_unprocessable();
    rule(json!({ "allowed": false })).await.assert_created();
    refused("banned", paper, "doesn’t sell").await?;
    rule(json!({ "valid_days": 7 })).await.assert_created();
    refused("old", paper, "too old").await?;
    rule(json!({ "needs_address": true })).await.assert_created();
    refused("address", paper, "address").await?;
    rule(json!({ "needs_address": true, "needs_scan": true }))
        .await
        .assert_created();
    let complete = prescription(&world, &app, "two", medicine_id, json!("Synthetic street 1")).await;
    refused("scan", complete, "scan").await?;
    app.post(format!("/api/v1/prescriptions/{complete}/scans"))
        .acting_as(&world.pharmacist)
        .attach("scan", Attachment::fake_image("rx.png", 20, 20))
        .await
        .assert_created();
    let sold = dispense(&world, &app, "live", medicine_id, complete).await?;
    sold.assert_created().assert_json_path("data.seller.live", json!(true));

    // The register shows both sales to those who may see patients. Nobody else...
    let path = "/api/v1/compliance/register?from=2026-01-01&to=2026-12-31";
    let register = app.get(path).acting_as(&owner).await;
    register.assert_ok();
    let line = &register.json()["data"][0];
    assert_eq!(register.json()["data"].as_array().unwrap().len(), 2);
    for (field, value) in [
        ("patient_name", "Synthetic Patient"),
        ("patient_address", "Synthetic street 1"),
        ("prescriber_registration", "REG-1"),
        ("batch_no", "B1"),
        ("classification", "schedule_h1"),
    ] {
        assert_eq!(line[field], value);
    }
    for user in [&world.cashier, &world.manager, &world.asha.admin] {
        app.get(path).acting_as(user).await.assert_forbidden();
    }
    let other = World::new("birch").await?;
    let theirs = app.get(path).acting_as(&other.pharmacist).await;
    theirs.assert_ok().assert_json_path("data", json!([]));

    // Without a licence a live branch sells nothing at all...
    let withdrawal = json!({ "reason": "Suspended" });
    post(
        &app,
        &owner,
        &format!("/compliance/licences/{licence}/withdrawal"),
        withdrawal,
    )
    .await
    .assert_no_content();
    refused("unlicensed", complete, "no licence").await?;

    // No patient, address or prescriber reached the audit trail...
    let leaked = db::query!(
        "SELECT COUNT(*) FROM audit_events
         WHERE details LIKE '%Synthetic Patient%' OR details LIKE '%street%' OR details LIKE '%Dr Test%'"
    )
    .scalar::<i64>()
    .await?;
    assert_eq!(leaked, Some(0));

    Ok(())
}

#[laravel::test]
async fn a_scan_is_encrypted_and_opens_only_for_those_who_see_patients(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let (world, other) = (World::new("asha").await?, World::new("birch").await?);
    let (_, paper) = prescribed(&world, &app).await?;
    let upload = async |user: &User, file: Attachment| {
        app.post(format!("/api/v1/prescriptions/{paper}/scans"))
            .acting_as(user)
            .attach("scan", file)
            .await
    };
    let page = b"<html><script>alert(1)</script>".to_vec();
    upload(&world.pharmacist, Attachment::from_data(page, "rx.png"))
        .await
        .assert_unprocessable();
    let pdf = b"%PDF-1.4\nsynthetic prescription".to_vec();
    upload(&world.cashier, Attachment::from_data(pdf.clone(), "rx.pdf"))
        .await
        .assert_forbidden();
    upload(&other.pharmacist, Attachment::from_data(pdf.clone(), "rx.pdf"))
        .await
        .assert_not_found();
    let scan = upload(&world.pharmacist, Attachment::from_data(pdf.clone(), "../../rx.html")).await;
    scan.assert_created();

    let path = db::query!("SELECT path FROM prescription_scans")
        .scalar::<String>()
        .await?
        .unwrap();
    assert!(path.starts_with(&format!("tenants/{}/", world.tenant_id())) && !path.contains(".."));
    let stored = String::from_utf8(storage::get(&path).await?.to_vec())?;
    assert!(!stored.contains("synthetic"));

    let open = async |user: &User| {
        app.get(format!("/api/v1/prescription-scans/{}", id(&scan)))
            .acting_as(user)
            .await
    };
    let shown = open(&world.pharmacist).await;
    shown
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("cache-control", "no-store");
    assert_eq!(shown.text().as_bytes(), pdf);
    open(&world.cashier).await.assert_forbidden();
    open(&other.pharmacist).await.assert_not_found();
    let views = db::query!("SELECT COUNT(*) FROM audit_events WHERE action = 'prescription.scan.viewed'")
        .scalar::<i64>()
        .await?;
    assert_eq!(views, Some(1));

    Ok(())
}

#[laravel::test]
async fn a_recall_finds_every_pack_and_ends_when_none_is_left(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (receipt, batch) = received(&app, &world).await?;
    let medicine_id = only_id("medicines").await?;
    let sale = json!({
        "items": [{ "medicine_id": medicine_id, "unit_id": world.unit(medicine_id, "strip").await?, "quantity": 2 }],
        "expected_total": "100.00", "customer_name": "Synthetic Buyer", "customer_phone": "99",
        "payments": [{ "mode": "cash", "amount": "100.00" }],
    });
    world
        .send(&app, &world.cashier, "/sales", "sale", sale.clone())
        .await
        .assert_created();

    let change = async |status: &str| {
        app.patch(format!("/api/v1/batches/{batch}"))
            .acting_as(&world.manager)
            .json(json!({ "status": status, "reason": "Maker's letter", "notice": "NOTICE-7" }))
            .await
    };
    change("recalled").await.assert_ok();
    world
        .send(&app, &world.cashier, "/sales", "after", sale)
        .await
        .assert_conflict();
    change("active").await.assert_conflict();
    change("recalled").await.assert_ok();
    app.assert_database_count("recalls", 1).await;
    let recall = only_id("recalls").await?;
    let path = format!("/api/v1/recalls/{recall}");
    let trace = app.get(&path).acting_as(&world.manager).await;
    trace.assert_ok();
    let data = &trace.json()["data"];
    assert_eq!((&data["notice"], &data["status"]), (&json!("NOTICE-7"), &json!("open")));
    assert_eq!(data["stock"][0]["quantity"], 90);
    assert_eq!(
        (&data["receipts"][0]["quantity"], &data["receipts"][0]["returned"]),
        (&json!(110), &json!(0))
    );
    assert_eq!(
        (&data["sales"][0]["customer_name"], &data["sales"][0]["quantity"]),
        (&json!("Synthetic Buyer"), &json!(20))
    );
    // A storekeeper finds the packs, but doesn't learn who bought them. Another tenant finds nothing...
    app.get(&path)
        .acting_as(&world.keeper)
        .await
        .assert_ok()
        .assert_json_path("data.sales.0.customer_name", json!(null));
    app.get(&path).acting_as(&world.cashier).await.assert_forbidden();
    let other = World::new("birch").await?;
    app.get(&path).acting_as(&other.manager).await.assert_not_found();

    let close = async |withdraw: bool| {
        let body = json!({ "withdraw": withdraw, "outcome": "Done" });
        post(&app, &world.manager, &format!("/recalls/{recall}/close"), body).await
    };
    close(false).await.assert_conflict();
    let store = world.store(&world.asha.branch).await?;
    let back = json!({
        "goods_receipt_id": receipt, "reason": "Recalled",
        "lines": [{
            "goods_receipt_item_id": only_id("goods_receipt_items").await?, "location_id": store,
            "bucket": "saleable", "quantity": 40,
        }],
    });
    world
        .send(&app, &world.buyer, "/purchase-returns", "back", back)
        .await
        .assert_created();
    let destroy = json!({
        "kind": "disposal", "location_id": store, "reason": "Recalled", "method": "Burned by a licensed firm",
        "witness": "Demo manager", "certificate": "C-1",
        "lines": [{ "batch_id": batch, "bucket": "saleable", "quantity": -50 }],
    });
    let asked = post(&app, &world.keeper, "/inventory/adjustments", destroy).await;
    asked.assert_created();
    close(false).await.assert_conflict();
    let decision = format!("/inventory/adjustments/{}/decision", id(&asked));
    post(&app, &world.manager, &decision, json!({ "approve": true }))
        .await
        .assert_no_content();
    let note = json!({ "note": "Called the buyer" });
    post(&app, &world.keeper, &format!("/recalls/{recall}/actions"), note.clone())
        .await
        .assert_no_content();
    close(false).await.assert_no_content();
    close(false).await.assert_conflict();
    post(&app, &world.keeper, &format!("/recalls/{recall}/actions"), note)
        .await
        .assert_conflict();
    change("active").await.assert_conflict();
    assert_eq!(reconcile(world.tenant_id()).await?, []);
    assert_eq!(accounting::unbalanced(world.tenant_id()).await?, Vec::<i64>::new());

    Ok(())
}

#[laravel::test]
async fn a_mistaken_recall_leaves_the_batch_blocked(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "PARA").await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 10).await?;
    let change = async |status: &str| {
        app.patch(format!("/api/v1/batches/{batch}"))
            .acting_as(&world.manager)
            .json(json!({ "status": status, "reason": "x" }))
            .await
    };
    change("recalled").await.assert_ok();
    let recall = only_id("recalls").await?;
    let body = json!({ "withdraw": true, "outcome": "Wrong batch number" });
    post(&app, &world.keeper, &format!("/recalls/{recall}/close"), body.clone())
        .await
        .assert_forbidden();
    post(&app, &world.manager, &format!("/recalls/{recall}/close"), body)
        .await
        .assert_no_content();
    let status = db::query!("SELECT status FROM medicine_batches WHERE id = {batch}")
        .scalar::<String>()
        .await?;
    assert_eq!(status.as_deref(), Some("blocked"));
    change("active").await.assert_ok();
    // It can be recalled again...
    change("recalled").await.assert_ok();
    app.assert_database_count("recalls", 2).await;

    Ok(())
}

#[laravel::test]
async fn expired_stock_is_listed_counted_and_destroyed_but_good_stock_is_not(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-01-15T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "PARA").await;
    let expired = world.batch(&app, medicine_id, "OLD", "12/2026").await;
    let soon = world.batch(&app, medicine_id, "SOON", "02/2027").await;
    let good = world.batch(&app, medicine_id, "GOOD", "12/2030").await;
    for batch in [expired, soon, good] {
        world.stock(medicine_id, batch, Bucket::Saleable, 20).await?;
    }

    let list = app.get("/api/v1/expiry?within=90").acting_as(&world.keeper).await;
    let numbers: Vec<_> = list.json()["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["batch_no"].clone())
        .collect();
    assert_eq!(numbers, ["OLD", "SOON"]);
    assert!(list.json()["data"][0].get("value").is_none());
    app.get("/api/v1/expiry")
        .acting_as(&world.manager)
        .await
        .assert_json_path("data.0.value", json!("50.00"));
    // 40 tablets can still be sold, below the level of 100...
    app.get("/api/v1/low-stock")
        .acting_as(&world.keeper)
        .await
        .assert_json_path("data.0.saleable", json!(40));
    let alerts = app.get("/api/v1/alerts").acting_as(&world.keeper).await;
    assert_eq!(
        alerts.json()["data"],
        json!([
            { "kind": "expired", "count": 1 }, { "kind": "expiring", "count": 1 }, { "kind": "low_stock", "count": 1 },
        ])
    );
    app.get("/api/v1/alerts")
        .acting_as(&world.cashier)
        .await
        .assert_ok()
        .assert_json_path("data", json!([]));

    let destroy = async |batch: i64, quantity: i64, method: Value| {
        let body = json!({
            "kind": "disposal", "location_id": world.store(&world.asha.branch).await.unwrap(), "reason": "Expired",
            "method": method, "lines": [{ "batch_id": batch, "bucket": "saleable", "quantity": quantity }],
        });
        post(&app, &world.keeper, "/inventory/adjustments", body).await
    };
    destroy(good, -5, json!("Burned")).await.assert_unprocessable();
    destroy(expired, 5, json!("Burned")).await.assert_unprocessable();
    destroy(expired, -5, json!(null)).await.assert_unprocessable();
    let asked = destroy(expired, -20, json!("Burned")).await;
    asked.assert_created();
    let decision = format!("/inventory/adjustments/{}/decision", id(&asked));
    post(&app, &world.manager, &decision, json!({ "approve": true }))
        .await
        .assert_no_content();
    assert_eq!(world.on_hand(&world.asha.branch, expired, Bucket::Saleable).await?, 0);
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

/// scripts/restore.sh relies on this command to tell a sound restore from a bad one.
#[laravel::test]
async fn the_data_check_finds_what_a_bad_restore_would_leave(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let world = World::new("asha").await?;
    let (_, paper) = prescribed(&world, &app).await?;
    app.post(format!("/api/v1/prescriptions/{paper}/scans"))
        .acting_as(&world.pharmacist)
        .attach("scan", Attachment::from_data(b"%PDF-1.4\nsynthetic".to_vec(), "rx.pdf"))
        .await
        .assert_created();
    app.command("data:check").await.assert_successful();

    db::query!("UPDATE stock_balances SET quantity = quantity + 1")
        .update()
        .await?;
    app.command("data:check").await.assert_failed();
    db::query!("UPDATE stock_balances SET quantity = quantity - 1")
        .update()
        .await?;
    app.command("data:check").await.assert_successful();

    // A journal entry that lost its lines...
    let (tenant_id, branch_id, now) = (world.tenant_id(), world.asha.branch.id, laravel::now());
    let entry = db::query!(
        "INSERT INTO journal_entries (tenant_id, branch_id, entry_date, reference_type, narration, created_at)
         VALUES ({tenant_id}, {branch_id}, '2026-12-28', 'manual', 'Lost its lines', {now})"
    )
    .insert_returning_id()
    .await?;
    app.command("data:check").await.assert_failed();
    db::query!("DELETE FROM journal_entries WHERE id = {entry}")
        .delete()
        .await?;
    app.command("data:check").await.assert_successful();

    let path = db::query!("SELECT path FROM prescription_scans")
        .scalar::<String>()
        .await?
        .unwrap();
    storage::delete(&path).await?;
    app.command("data:check").await.assert_failed();

    Ok(())
}
