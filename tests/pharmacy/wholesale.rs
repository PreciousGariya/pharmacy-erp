use app::modules::inventory::{Bucket, reconcile};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::world::{World, id, medicine};

/// Quotes one line for a customer and returns it.
async fn quote(app: &Application, world: &World, customer: i64, line: Value) -> Value {
    let quoted = app
        .post("/api/v1/sales/quote")
        .acting_as(&world.pharmacist)
        .json(json!({ "items": [line], "customer_id": customer }))
        .await;
    quoted.assert_ok();

    quoted.json()["data"]["lines"][0].clone()
}

async fn prices(app: &Application, world: &World, medicine_id: i64, prices: Value) -> TestResponse {
    app.put(format!("/api/v1/medicines/{medicine_id}/wholesale-prices"))
        .acting_as(&world.manager)
        .json(json!({ "prices": prices }))
        .await
}

fn buyer(licence_until: &str) -> Value {
    json!({
        "name": "Corner Medicals", "gstin": "27ABCDE1234F1Z5", "address": "2 Market Road", "credit_limit": "10000",
        "kind": "wholesale", "drug_licence": "TEST-20B", "licence_valid_until": licence_until, "credit_days": 30,
        "status": "active",
    })
}

#[laravel::test]
async fn a_licensed_buyer_gets_packs_at_wholesale_prices_and_terms(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-10T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "PARA").await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 1000).await?;
    let (tablet, strip, box_of_100) = (
        world.unit(medicine_id, "tablet").await?,
        world.unit(medicine_id, "strip").await?,
        world.unit(medicine_id, "box").await?,
    );
    // Whoever sells may add a customer, but not give them terms...
    app.post("/api/v1/customers")
        .acting_as(&world.cashier)
        .json(buyer("2026-12-31"))
        .await
        .assert_forbidden();
    let customer = app
        .post("/api/v1/customers")
        .acting_as(&world.accountant)
        .json(buyer("2026-12-31"))
        .await;
    customer.assert_created();
    let customer = id(&customer);
    let line = |unit: i64, quantity: i64| json!({ "medicine_id": medicine_id, "unit_id": unit, "quantity": quantity });

    let unpriced = quote(&app, &world, customer, line(box_of_100, 1)).await;
    assert!(
        unpriced["problem"].as_str().unwrap().contains("no wholesale price"),
        "{unpriced}"
    );
    let tiers = json!([
        { "min_quantity": 100, "price": "40.00", "price_quantity": 10 },
        { "min_quantity": 500, "price": "350.00", "price_quantity": 100 },
    ]);
    app.put(format!("/api/v1/medicines/{medicine_id}/wholesale-prices"))
        .acting_as(&world.cashier)
        .json(json!({ "prices": tiers }))
        .await
        .assert_forbidden();
    prices(&app, &world, medicine_id, tiers).await.assert_no_content();
    for (item, problem) in [
        (line(tablet, 200), "whole packs"),
        (line(strip, 9), "no wholesale price"),
    ] {
        let refused = quote(&app, &world, customer, item).await;
        assert!(refused["problem"].as_str().unwrap().contains(problem), "{refused}");
    }
    for (item, total) in [
        (line(strip, 10), "400"),
        (line(box_of_100, 4), "1600"),
        (line(box_of_100, 5), "1750"),
    ] {
        let priced = quote(&app, &world, customer, item).await;
        assert_eq!(priced["problem"], json!(null));
        let sum: laravel::numeric::Decimal = priced["total"].as_str().unwrap().parse()?;
        assert_eq!(sum, total.parse()?);
    }

    let body = json!({
        "items": [line(box_of_100, 5)], "customer_id": customer, "expected_total": "1750.00", "payments": [],
    });
    let sold = world.send(&app, &world.pharmacist, "/sales", "one", body).await;
    sold.assert_created()
        .assert_json_path("data.due_on", json!("2026-02-09"))
        .assert_json_path("data.buyer.gstin", json!("27ABCDE1234F1Z5"))
        .assert_json_path("data.buyer.drug_licence", json!("TEST-20B"))
        .assert_json_path("data.items.0.price", json!("35.0000"));

    // A price above the MRP, and a licence that ended...
    prices(
        &app,
        &world,
        medicine_id,
        json!([{ "min_quantity": 1, "price": "5.01", "price_quantity": 1 }]),
    )
    .await
    .assert_no_content();
    let dear = quote(&app, &world, customer, line(strip, 1)).await;
    assert!(dear["problem"].as_str().unwrap().contains("MRP"), "{dear}");
    app.travel_to("2027-01-01T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let ended = quote(&app, &world, customer, line(strip, 1)).await;
    assert!(ended["problem"].as_str().unwrap().contains("licence"), "{ended}");
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

#[laravel::test]
async fn scheduled_medicines_go_wholesale_only_by_the_compliance_rules(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-01-10T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    let world = World::new("asha").await?;
    let mut body = medicine("RX");
    body["classification"] = json!("schedule_h1");
    body["prescription_required"] = json!(true);
    let medicine_id = world.add(&app, body).await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 100).await?;
    prices(
        &app,
        &world,
        medicine_id,
        json!([{ "min_quantity": 1, "price": "40", "price_quantity": 10 }]),
    )
    .await
    .assert_no_content();
    let customer = app
        .post("/api/v1/customers")
        .acting_as(&world.accountant)
        .json(buyer("2026-12-31"))
        .await;
    let line = json!({ "medicine_id": medicine_id, "unit_id": world.unit(medicine_id, "strip").await?, "quantity": 1 });
    let refused = quote(&app, &world, id(&customer), line.clone()).await;
    assert!(
        refused["problem"].as_str().unwrap().contains("prescription"),
        "{refused}"
    );

    let owner = world.asha.member("Compliance owner", Some(&world.asha.branch)).await?.0;
    app.post("/api/v1/compliance/policies")
        .acting_as(&owner)
        .json(json!({
            "classification": "schedule_h1", "allowed": true, "needs_registration": true, "needs_address": true,
            "needs_scan": true, "wholesale": true, "valid_days": 30, "reference": "Synthetic",
            "effective_from": "2026-01-10",
        }))
        .await
        .assert_created();
    assert_eq!(
        quote(&app, &world, id(&customer), line.clone()).await["problem"],
        json!(null)
    );
    // The rule is for the licensed buyer, not for the counter...
    let counter = app
        .post("/api/v1/sales/quote")
        .acting_as(&world.pharmacist)
        .json(json!({ "items": [line] }))
        .await;
    assert!(
        counter.json()["data"]["lines"][0]["problem"]
            .as_str()
            .unwrap()
            .contains("prescription")
    );

    Ok(())
}
