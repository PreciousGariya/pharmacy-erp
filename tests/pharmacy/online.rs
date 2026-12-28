//! Phase 09 gate: the online shop shows little, promises nothing, and never goes around the checkout.
use app::modules::inventory::{Bucket, reconcile};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{db, task};
use serde_json::Value;

use crate::world::{World, id, medicine};

const TOKEN: &str = "customer-key-0123456789-0123456789";

async fn open_shop(app: &Application, world: &World, slug: &str) {
    app.put("/api/v1/online-shop")
        .acting_as(&world.asha.admin)
        .json(json!({ "slug": slug, "open": true, "hold_hours": 24, "notice": null }))
        .await
        .assert_no_content();
}

async fn publish(app: &Application, world: &World, medicine_id: i64) -> TestResponse {
    app.put(format!("/api/v1/online-shop/medicines/{medicine_id}"))
        .acting_as(&world.manager)
        .json(json!({ "published": true }))
        .await
}

fn body(token: &str, medicine_id: i64, unit_id: i64, quantity: i64) -> Value {
    json!({
        "token": token, "name": "Synthetic Customer", "phone": "+91 90000 00000",
        "items": [{ "medicine_id": medicine_id, "unit_id": unit_id, "quantity": quantity }],
    })
}

async fn order(app: &Application, slug: &str, body: Value) -> TestResponse {
    app.post(format!("/api/v1/shops/{slug}/orders")).json(body).await
}

async fn status(app: &Application, token: &str) -> String {
    let answer = app
        .post("/api/v1/shop-orders/status")
        .json(json!({ "token": token }))
        .await;
    answer.assert_ok();

    answer.json()["data"]["status"].as_str().unwrap().to_owned()
}

async fn decide(app: &Application, world: &World, order_id: i64, accept: bool) -> TestResponse {
    app.post(format!("/api/v1/online-orders/{order_id}/decision"))
        .acting_as(&world.pharmacist)
        .json(json!({ "accept": accept, "reason": if accept { json!(null) } else { json!("Sold out") } }))
        .await
}

async fn latest() -> laravel::Result<i64> {
    Ok(db::query!("SELECT MAX(id) FROM online_orders")
        .scalar::<i64>()
        .await?
        .unwrap())
}

fn sale(medicine_id: i64, unit_id: i64, quantity: i64, order_id: Option<i64>, total: &str) -> Value {
    json!({
        "items": [{ "medicine_id": medicine_id, "unit_id": unit_id, "quantity": quantity }],
        "online_order_id": order_id, "expected_total": total,
        "payments": [{ "mode": "upi", "amount": total, "reference": "UPI-1" }],
    })
}

#[laravel::test]
async fn an_order_is_a_request_until_staff_accept_it_and_the_counter_sells_it(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-28T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "WEB").await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 30).await?;
    let strip = world.unit(medicine_id, "strip").await?;
    app.get("/api/v1/shops/asha-main").await.assert_not_found();
    open_shop(&app, &world, "asha-main").await;
    order(&app, "asha-main", body(TOKEN, medicine_id, strip, 1))
        .await
        .assert_unprocessable();
    publish(&app, &world, medicine_id).await.assert_no_content();

    // The window shows a price, but neither the stock nor the batch...
    let window = app.get("/api/v1/shops/asha-main").await;
    window
        .assert_ok()
        .assert_json_path("shop.trial", true)
        .assert_json_path("data.0.packs.1.price", "50.00");
    for secret in ["available", "batch", "\"30\"", "cost", "sku"] {
        assert!(!window.text().contains(secret), "{secret}");
    }

    let first = order(&app, "asha-main", body(TOKEN, medicine_id, strip, 2)).await;
    first.assert_created().assert_json_path("data.estimate", "100.0000");
    assert!(!first.text().contains("Synthetic Customer"));
    order(&app, "asha-main", body(TOKEN, medicine_id, strip, 2))
        .await
        .assert_created();
    order(&app, "asha-main", body(TOKEN, medicine_id, strip, 1))
        .await
        .assert_conflict();
    app.assert_database_count("online_orders", 1).await;
    app.assert_database_empty("stock_reservations").await;
    app.assert_database_missing("online_orders", json!({ "token_hash": TOKEN }))
        .await;

    let order_id = latest().await?;
    world
        .send(
            &app,
            &world.pharmacist,
            "/sales",
            "early",
            sale(medicine_id, strip, 2, Some(order_id), "100"),
        )
        .await
        .assert_conflict();
    decide(&app, &world, order_id, true).await.assert_no_content();
    decide(&app, &world, order_id, true).await.assert_conflict();
    assert_eq!(status(&app, TOKEN).await, "accepted");
    // Two of the three strips are kept for the order...
    let others = sale(medicine_id, strip, 2, None, "100");
    world
        .send(&app, &world.cashier, "/sales", "others", others)
        .await
        .assert_conflict();
    let collect = sale(medicine_id, strip, 2, Some(order_id), "100");
    let sold = world
        .send(&app, &world.pharmacist, "/sales", "collect", collect.clone())
        .await;
    sold.assert_created();
    let again = world
        .send(&app, &world.pharmacist, "/sales", "collect", collect.clone())
        .await;
    assert_eq!(id(&again), id(&sold));
    world
        .send(&app, &world.pharmacist, "/sales", "twice", collect)
        .await
        .assert_conflict();
    assert_eq!(status(&app, TOKEN).await, "collected");
    app.post("/api/v1/shop-orders/cancellation")
        .json(json!({ "token": TOKEN }))
        .await
        .assert_conflict();
    app.assert_database_empty("stock_reservations").await;
    assert_eq!(world.on_hand(&world.asha.branch, batch, Bucket::Saleable).await?, 10);
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    let trail = db::query!("SELECT CAST(JSON_ARRAYAGG(details) AS CHAR) FROM audit_events")
        .scalar::<String>()
        .await?
        .unwrap();
    assert!(!trail.contains("Synthetic Customer") && !trail.contains("90000") && !trail.contains(TOKEN));

    Ok(())
}

#[laravel::test]
async fn an_order_ends_by_itself_and_its_stock_is_free_again(app: Application) -> laravel::Result<()> {
    let start = "2026-12-28T06:00:00Z".parse::<laravel::time::Timestamp>()?;
    app.travel_to(start);
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "WEB").await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 20).await?;
    let strip = world.unit(medicine_id, "strip").await?;
    open_shop(&app, &world, "asha-main").await;
    publish(&app, &world, medicine_id).await.assert_no_content();
    let key = |n: i32| format!("{TOKEN}-{n}");
    let wants = |n: i32| body(&key(n), medicine_id, strip, 2);

    // Two people may ask for the same last packs. Only one gets them...
    order(&app, "asha-main", wants(1)).await.assert_created();
    let one = latest().await?;
    order(&app, "asha-main", wants(2)).await.assert_created();
    let two = latest().await?;
    let mut answers = task::map([one, two], 2, async |id| {
        Ok::<_, laravel::Error>(decide(&app, &world, id, true).await.status().as_u16())
    })
    .await?;
    answers.sort_unstable();
    assert_eq!(answers, [204, 409]);

    app.travel_to(start + laravel::time::SignedDuration::from_hours(25));
    for n in [1, 2] {
        assert_eq!(status(&app, &key(n)).await, "expired");
    }
    decide(&app, &world, one, true).await.assert_conflict();
    for id in [one, two] {
        let late = sale(medicine_id, strip, 2, Some(id), "100");
        world
            .send(&app, &world.pharmacist, "/sales", &format!("late-{id}"), late)
            .await
            .assert_conflict();
    }
    // Nobody had to clean up...
    order(&app, "asha-main", wants(3)).await.assert_created();
    let three = latest().await?;
    decide(&app, &world, three, true).await.assert_no_content();
    app.post("/api/v1/shop-orders/cancellation")
        .json(json!({ "token": key(3) }))
        .await
        .assert_ok()
        .assert_json_path("data.status", "cancelled");
    let anyone = sale(medicine_id, strip, 2, None, "100");
    world
        .send(&app, &world.cashier, "/sales", "anyone", anyone)
        .await
        .assert_created();

    Ok(())
}

#[laravel::test]
async fn the_shop_never_goes_around_the_rules_the_plan_or_the_tenant(app: Application) -> laravel::Result<()> {
    let (world, other) = (World::new("asha").await?, World::new("birch").await?);
    let mut scheduled = medicine("RX");
    scheduled["classification"] = json!("schedule_h");
    scheduled["prescription_required"] = json!(true);
    let medicine_id = world.add(&app, scheduled).await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 30).await?;
    let strip = world.unit(medicine_id, "strip").await?;
    open_shop(&app, &world, "asha-main").await;
    app.put("/api/v1/online-shop")
        .acting_as(&other.asha.admin)
        .json(json!({ "slug": "asha-main", "open": true, "hold_hours": 24, "notice": null }))
        .await
        .assert_unprocessable();
    publish(&app, &world, medicine_id).await.assert_conflict();
    publish(&app, &other, medicine_id).await.assert_not_found();

    // The compliance owner allows the class online. The customer still needs a verified prescription...
    let owner = world.asha.member("Compliance owner", Some(&world.asha.branch)).await?.0;
    let policy = |online: bool| {
        json!({
            "classification": "schedule_h", "allowed": true, "needs_registration": false, "needs_address": false,
            "needs_scan": false, "online": online, "valid_days": null, "reference": "Synthetic",
            "effective_from": laravel::now().in_tz("Asia/Kolkata").unwrap().date(),
        })
    };
    let rule = async |online: bool| {
        app.post("/api/v1/compliance/policies")
            .acting_as(&owner)
            .json(policy(online))
            .await
            .assert_created();
    };
    rule(true).await;
    publish(&app, &world, medicine_id).await.assert_no_content();
    app.get("/api/v1/shops/asha-main")
        .await
        .assert_json_path("data.0.needs_prescription", true);
    order(&app, "asha-main", body(TOKEN, medicine_id, strip, 1))
        .await
        .assert_created();
    let order_id = latest().await?;
    app.post(format!("/api/v1/online-orders/{order_id}/decision"))
        .acting_as(&world.cashier)
        .json(json!({ "accept": true, "reason": null }))
        .await
        .assert_forbidden();
    decide(&app, &other, order_id, true).await.assert_not_found();
    decide(&app, &world, order_id, true).await.assert_no_content();
    let paperless = sale(medicine_id, strip, 1, Some(order_id), "50");
    let refused = world
        .send(&app, &world.pharmacist, "/sales", "paperless", paperless)
        .await;
    refused.assert_conflict();
    assert!(refused.text().contains("verified prescription"));

    // When the rules change, the shop follows at once...
    rule(false).await;
    app.get("/api/v1/shops/asha-main")
        .await
        .assert_json_path("data", json!([]));
    order(&app, "asha-main", body(&format!("{TOKEN}-2"), medicine_id, strip, 1))
        .await
        .assert_unprocessable();

    let none = app.get("/api/v1/online-orders").acting_as(&other.pharmacist).await;
    none.assert_ok().assert_json_path("data", json!([]));
    app.get("/api/v1/online-orders")
        .acting_as(&world.keeper)
        .await
        .assert_forbidden();
    app.post("/api/v1/shop-orders/status")
        .json(json!({ "token": format!("{TOKEN}-9") }))
        .await
        .assert_not_found();

    // Without the feature in the plan the shop is closed, and so is the way to open it...
    db::query!("UPDATE plans SET features = JSON_ARRAY()").update().await?;
    app.get("/api/v1/shops/asha-main").await.assert_not_found();
    app.put("/api/v1/online-shop")
        .acting_as(&world.asha.admin)
        .json(json!({ "slug": "asha-main", "open": true, "hold_hours": 24, "notice": null }))
        .await
        .assert_conflict();

    Ok(())
}
