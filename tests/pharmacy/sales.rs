use app::modules::inventory::{Bucket, reconcile};
use app::modules::users::User;
use laravel::db;
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::world::{World, id, medicine};

/// A cart of `packs` of one unit, paid in cash.
fn cart(medicine_id: i64, unit_id: i64, packs: i64, total: &str) -> Value {
    json!({
        "items": [{ "medicine_id": medicine_id, "unit_id": unit_id, "quantity": packs }],
        "expected_total": total,
        "payments": [{ "mode": "cash", "amount": total }],
    })
}

async fn sell(world: &World, app: &Application, user: &User, key: &str, body: Value) -> TestResponse {
    world.send(app, user, "/sales", key, body).await
}

/// `50.00 for 10 tablets` stock of one batch.
async fn stocked(world: &World, app: &Application, sku: &str, quantity: i64) -> laravel::Result<(i64, i64)> {
    let medicine_id = world.medicine(app, sku).await;
    let batch = world.batch(app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, quantity).await?;

    Ok((medicine_id, batch))
}

#[laravel::test]
async fn strips_and_loose_tablets_sell_from_the_first_batch_to_expire(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (medicine_id, later) = stocked(&world, &app, "PARA", 100).await?;
    let first = world.batch(&app, medicine_id, "B0", "06/2029").await;
    world.stock(medicine_id, first, Bucket::Saleable, 15).await?;
    let (tablet, strip) = (
        world.unit(medicine_id, "tablet").await?,
        world.unit(medicine_id, "strip").await?,
    );
    let items = json!([
        { "medicine_id": medicine_id, "unit_id": strip, "quantity": 2 },
        { "medicine_id": medicine_id, "unit_id": tablet, "quantity": 3 },
    ]);

    let quote = app
        .post("/api/v1/sales/quote")
        .acting_as(&world.cashier)
        .json(json!({ "items": items }))
        .await;
    quote.assert_ok().assert_json_path("data.total", json!("115.00"));
    let line = &quote.json()["data"]["lines"][0];
    assert_eq!(
        (&line["parts"][0]["batch_no"], &line["parts"][0]["quantity"]),
        (&json!("B0"), &json!(15))
    );
    assert_eq!(world.on_hand(&world.asha.branch, first, Bucket::Saleable).await?, 15);

    let mut checkout = json!({
        "items": items, "expected_total": "115.00", "customer_name": "Walk-in",
        "payments": [
            { "mode": "cash", "amount": "15.00", "tendered": "20.00" },
            { "mode": "upi", "amount": "100.00", "reference": "UPI-1" },
        ],
    });
    let sold = sell(&world, &app, &world.cashier, "one", checkout.clone()).await;
    sold.assert_created();
    let sale = &sold.json()["data"];
    assert_eq!(sale["number"], "MAIN-2627-00001");
    assert_eq!(sale["items"].as_array().unwrap().len(), 3);
    assert_eq!(
        (&sale["taxable"], &sale["tax"]),
        (&json!("102.6700"), &json!("12.3300"))
    );
    assert!(sale["items"][0].get("cost").is_none());
    assert_eq!(world.on_hand(&world.asha.branch, first, Bucket::Saleable).await?, 0);
    assert_eq!(world.on_hand(&world.asha.branch, later, Bucket::Saleable).await?, 92);

    // A double click sells once, and the same key can't sell something else...
    let again = sell(&world, &app, &world.cashier, "one", checkout.clone()).await;
    again.assert_created();
    assert_eq!(id(&again), id(&sold));
    checkout["customer_name"] = json!("Someone else");
    sell(&world, &app, &world.cashier, "one", checkout)
        .await
        .assert_conflict();
    app.assert_database_count("sales", 1).await;
    app.assert_database_count("payments", 2).await;
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    // The next invoice follows, a manager sees the cost, and no one else's tenant sees the sale...
    sell(
        &world,
        &app,
        &world.cashier,
        "two",
        cart(medicine_id, tablet, 1, "5.00"),
    )
    .await
    .assert_created()
    .assert_json_path("data.number", json!("MAIN-2627-00002"));
    let path = format!("/api/v1/sales/{}", id(&sold));
    app.get(&path)
        .acting_as(&world.manager)
        .await
        .assert_ok()
        .assert_json_path("data.items.0.cost", json!("37.5000"));
    let other = World::new("birch").await?;
    app.get(&path).acting_as(&other.cashier).await.assert_not_found();
    app.get(&path).acting_as(&world.keeper).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn an_invoice_keeps_the_company_it_was_sold_by(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (medicine_id, _) = stocked(&world, &app, "PARA", 100).await?;
    let tablet = world.unit(medicine_id, "tablet").await?;
    let rename = async |name: &str, gstin: &str| {
        app.put("/api/v1/company")
            .acting_as(&world.asha.admin)
            .json(json!({ "name": name, "gstin": gstin, "pan": "ABCDE1234F" }))
            .await
            .assert_ok();
    };
    rename("First name", "27ABCDE1234F1Z5").await;
    let body = cart(medicine_id, tablet, 1, "5.00");
    let sold = sell(&world, &app, &world.cashier, "one", body.clone()).await;
    sold.assert_created();
    rename("Second name", "29ABCDE1234F1Z5").await;

    app.get(format!("/api/v1/sales/{}", id(&sold)))
        .acting_as(&world.cashier)
        .await
        .assert_ok()
        .assert_json_path("data.seller.company.name", "First name")
        .assert_json_path("data.seller.company.pan", "ABCDE1234F")
        // The branch has none of its own...
        .assert_json_path("data.seller.gstin", "27ABCDE1234F1Z5");
    let branch = world.asha.branch.id;
    app.patch(format!("/api/v1/branches/{branch}"))
        .acting_as(&world.asha.admin)
        .json(json!({ "gstin": "07ABCDE1234F1Z5" }))
        .await
        .assert_ok();
    sell(&world, &app, &world.cashier, "two", body)
        .await
        .assert_created()
        .assert_json_path("data.seller.company.name", "Second name")
        .assert_json_path("data.seller.gstin", "07ABCDE1234F1Z5");

    Ok(())
}

#[laravel::test]
async fn a_sale_needs_the_right_price_money_and_medicine(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (medicine_id, batch) = stocked(&world, &app, "PARA", 20).await?;
    let strip = world.unit(medicine_id, "strip").await?;
    let attempt = async |key: &str, body: Value| sell(&world, &app, &world.cashier, key, body).await;

    attempt("stock", cart(medicine_id, strip, 3, "150.00"))
        .await
        .assert_conflict();
    attempt("price", cart(medicine_id, strip, 1, "49.00"))
        .await
        .assert_conflict();
    let mut short = cart(medicine_id, strip, 1, "50.00");
    short["payments"][0]["amount"] = json!("40.00");
    attempt("short", short).await.assert_unprocessable();
    let mut unproven = cart(medicine_id, strip, 1, "50.00");
    unproven["payments"][0]["mode"] = json!("card");
    attempt("unproven", unproven).await.assert_unprocessable();
    let mut cheap = cart(medicine_id, strip, 1, "45.00");
    cheap["items"][0]["discount_percent"] = json!("10");
    attempt("cheap", cheap.clone()).await.assert_conflict();
    let mut chosen = cart(medicine_id, strip, 1, "50.00");
    chosen["items"][0]["batch_id"] = json!(batch);
    chosen["items"][0]["batch_reason"] = json!("asked for it");
    attempt("chosen", chosen.clone()).await.assert_conflict();
    let box_id = world.unit(medicine_id, "box").await?;
    attempt("box", cart(medicine_id, box_id, 1, "500.00"))
        .await
        .assert_conflict();
    sell(
        &world,
        &app,
        &world.keeper,
        "keeper",
        cart(medicine_id, strip, 1, "50.00"),
    )
    .await
    .assert_forbidden();
    app.assert_database_count("sales", 0).await;

    // Within the branch's limit a discount is fine, and a pharmacist may choose the batch...
    app.patch(format!("/api/v1/branches/{}", world.asha.branch.id))
        .acting_as(&world.asha.admin)
        .json(json!({ "discount_limit": "10" }))
        .await
        .assert_ok();
    attempt("cheap", cheap)
        .await
        .assert_created()
        .assert_json_path("data.discount", json!("5.0000"));
    sell(&world, &app, &world.pharmacist, "chosen", chosen)
        .await
        .assert_created();

    // Unknown class or tax rate: fail closed...
    for (sku, field, value) in [
        ("CLASS", "classification", json!("unclassified")),
        ("TAX", "gst_rate", json!(null)),
    ] {
        let mut body = medicine(sku);
        body[field] = value;
        let medicine_id = world.add(&app, body).await;
        let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
        world.stock(medicine_id, batch, Bucket::Saleable, 10).await?;
        let strip = world.unit(medicine_id, "strip").await?;
        attempt(sku, cart(medicine_id, strip, 1, "50.00"))
            .await
            .assert_conflict();
    }
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

#[laravel::test]
async fn a_scheduled_medicine_needs_a_pharmacist_and_what_was_prescribed(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let mut body = medicine("AMOX");
    body["classification"] = json!("schedule_h");
    body["prescription_required"] = json!(true);
    let medicine_id = world.add(&app, body).await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 100).await?;
    let strip = world.unit(medicine_id, "strip").await?;

    let record = json!({
        "patient_name": "Test Patient", "prescriber_name": "Dr Demo", "issued_on": "2026-01-02",
        "items": [{ "medicine_id": medicine_id, "quantity": 20, "dosage": "1-0-1" }],
    });
    world
        .send(&app, &world.cashier, "/prescriptions", "rx", record.clone())
        .await
        .assert_forbidden();
    let recorded = world
        .send(&app, &world.pharmacist, "/prescriptions", "rx", record)
        .await;
    recorded.assert_created();
    let prescription_id = id(&recorded);

    let attempt = async |user, key: &str, packs: i64, prescription: Option<i64>| {
        let mut body = cart(medicine_id, strip, packs, &format!("{}.00", packs * 50));
        body["prescription_id"] = json!(prescription);
        sell(&world, &app, user, key, body).await
    };
    attempt(&world.pharmacist, "none", 1, None).await.assert_conflict();
    attempt(&world.pharmacist, "unverified", 1, Some(prescription_id))
        .await
        .assert_not_found();
    let decide = async |user| {
        app.post(format!("/api/v1/prescriptions/{prescription_id}/decision"))
            .acting_as(user)
            .json(json!({ "verify": true }))
            .await
    };
    decide(&world.cashier).await.assert_forbidden();
    decide(&world.pharmacist).await.assert_no_content();
    attempt(&world.cashier, "cashier", 1, Some(prescription_id))
        .await
        .assert_conflict();
    attempt(&world.pharmacist, "first", 1, Some(prescription_id))
        .await
        .assert_created();
    attempt(&world.pharmacist, "too-much", 2, Some(prescription_id))
        .await
        .assert_conflict();
    attempt(&world.pharmacist, "rest", 1, Some(prescription_id))
        .await
        .assert_created();
    attempt(&world.pharmacist, "again", 1, Some(prescription_id))
        .await
        .assert_conflict();

    // The trail tells who did what, but nothing about the patient...
    let leaks = db::query!("SELECT COUNT(*) FROM audit_events WHERE details LIKE '%Test Patient%'")
        .scalar::<i64>()
        .await?;
    assert_eq!(leaks, Some(0));

    Ok(())
}

#[laravel::test]
async fn a_held_cart_keeps_its_stock_until_it_is_sold_or_expires(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (medicine_id, _) = stocked(&world, &app, "PARA", 20).await?;
    let strip = world.unit(medicine_id, "strip").await?;
    let hold = async |key: &str| {
        let body = json!({
            "label": "Token 7", "items": [{ "medicine_id": medicine_id, "unit_id": strip, "quantity": 2 }],
        });
        world.send(&app, &world.cashier, "/held-sales", key, body).await
    };

    let held = hold("one").await;
    held.assert_created();
    hold("two").await.assert_conflict();
    let body = cart(medicine_id, strip, 2, "100.00");
    sell(&world, &app, &world.cashier, "other", body.clone())
        .await
        .assert_conflict();
    let mut resumed = body.clone();
    resumed["hold_id"] = json!(id(&held));
    sell(&world, &app, &world.cashier, "resumed", resumed)
        .await
        .assert_created();
    app.assert_database_count("stock_reservations", 0).await;
    app.assert_database_count("held_sales", 0).await;

    let (medicine_id, _) = stocked(&world, &app, "IBU", 20).await?;
    let strip = world.unit(medicine_id, "strip").await?;
    let items = json!([{ "medicine_id": medicine_id, "unit_id": strip, "quantity": 2 }]);
    world
        .send(
            &app,
            &world.cashier,
            "/held-sales",
            "three",
            json!({ "label": "Token 8", "items": items }),
        )
        .await
        .assert_created();
    app.travel_to(laravel::now().plus(31.minutes()).timestamp());
    sell(
        &world,
        &app,
        &world.cashier,
        "late",
        cart(medicine_id, strip, 2, "100.00"),
    )
    .await
    .assert_created();
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

#[laravel::test]
async fn returns_never_exceed_the_sale_and_come_back_at_their_cost(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (medicine_id, batch) = stocked(&world, &app, "PARA", 30).await?;
    let tablet = world.unit(medicine_id, "tablet").await?;
    let sold = sell(
        &world,
        &app,
        &world.cashier,
        "sale",
        cart(medicine_id, tablet, 7, "35.00"),
    )
    .await;
    sold.assert_created();
    let (sale_id, item_id) = (id(&sold), sold.json()["data"]["items"][0]["id"].as_i64().unwrap());
    let give_back = async |user, key: &str, quantity: i64, bucket: &str| {
        let body = json!({
            "reason": "wrong strength",
            "lines": [{ "sale_item_id": item_id, "quantity": quantity, "bucket": bucket }],
        });
        world
            .send(&app, user, &format!("/sales/{sale_id}/returns"), key, body)
            .await
    };

    give_back(&world.cashier, "a", 1, "quarantine").await.assert_forbidden();
    give_back(&world.manager, "b", 1, "saleable")
        .await
        .assert_unprocessable();
    give_back(&world.manager, "c", 8, "quarantine").await.assert_conflict();
    for _ in 0..2 {
        give_back(&world.manager, "d", 3, "quarantine").await.assert_created();
    }
    give_back(&world.manager, "e", 5, "quarantine").await.assert_conflict();
    give_back(&world.manager, "f", 4, "damaged").await.assert_created();
    give_back(&world.manager, "g", 1, "damaged").await.assert_conflict();

    // A credit note lists what came back that time...
    app.get(format!("/api/v1/sales/{sale_id}"))
        .acting_as(&world.cashier)
        .await
        .assert_ok()
        .assert_json_path("data.returns.0.items.0.quantity", json!(3))
        .assert_json_path("data.returns.0.items.0.total", json!("15.0000"))
        .assert_json_path("data.returns.1.items.0.sale_item_id", json!(item_id))
        .assert_json_path("data.returns.1.items.0.quantity", json!(4))
        .assert_json_count_at("data.returns.1.items", 1);

    // Parts of the money add up to exactly the money paid...
    let credited = db::query!("SELECT SUM(total), SUM(tax), SUM(cost) FROM sale_return_items")
        .select_one_as::<(
            laravel::numeric::Decimal,
            laravel::numeric::Decimal,
            laravel::numeric::Decimal,
        )>()
        .await?
        .unwrap();
    assert_eq!(credited, ("35".parse()?, "3.75".parse()?, "17.5".parse()?));
    app.get(format!("/api/v1/sales/{sale_id}"))
        .acting_as(&world.cashier)
        .await
        .assert_json_path("data.items.0.returned", json!(7));
    assert_eq!(world.on_hand(&world.asha.branch, batch, Bucket::Saleable).await?, 23);
    assert_eq!(world.on_hand(&world.asha.branch, batch, Bucket::Quarantine).await?, 3);
    assert_eq!(world.on_hand(&world.asha.branch, batch, Bucket::Damaged).await?, 4);

    // Half of 10.00 is 5.00, although its price and tax would round up to 4.47 and 0.54...
    let sold = sell(
        &world,
        &app,
        &world.cashier,
        "pair",
        cart(medicine_id, tablet, 2, "10.00"),
    )
    .await;
    let line = json!({ "sale_item_id": sold.json()["data"]["items"][0]["id"], "quantity": 1, "bucket": "quarantine" });
    let path = format!("/sales/{}/returns", id(&sold));
    let body = json!({ "reason": "spare", "lines": [line] });
    let half = world.send(&app, &world.manager, &path, "half", body).await;
    half.assert_created();
    app.assert_database_has(
        "sale_returns",
        json!({ "id": id(&half), "total": "5.0000", "tax": "0.5400" }),
    )
    .await;
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

fn race_app() -> Application {
    app::testing::committed(app::testing::configure(), "sale_race").create()
}

#[laravel::test(app = race_app)]
async fn six_checkouts_for_two_strips_make_two_sales(app: Application) -> laravel::Result<()> {
    app.command("migrate:fresh --force").await.assert_successful();
    let world = World::new("asha").await?;
    world.open_drawers(&app).await;
    let (medicine_id, batch) = stocked(&world, &app, "PARA", 20).await?;
    let strip = world.unit(medicine_id, "strip").await?;

    let statuses = task::map(1..=6, 6, async |customer: i64| {
        let body = cart(medicine_id, strip, 1, "50.00");
        let sold = sell(&world, &app, &world.cashier, &format!("customer-{customer}"), body).await;
        Ok::<_, laravel::Error>(sold.status().as_u16())
    })
    .await?;

    let count = |status: u16| statuses.iter().filter(|&&found| found == status).count();
    assert_eq!((count(201), count(409)), (2, 4), "{statuses:?}");
    assert_eq!(world.on_hand(&world.asha.branch, batch, Bucket::Saleable).await?, 0);
    for (table, rows) in [
        ("sales", 2),
        ("sale_items", 2),
        ("payments", 2),
        ("payment_allocations", 2),
    ] {
        app.assert_database_count(table, rows).await;
    }
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}
