use app::modules::inventory::{Bucket, reconcile};
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::world::{World, id, only_id};

fn batch(batch_no: &str) -> Value {
    json!({ "batch_no": batch_no, "expiry": "12/2030", "mrp": "50.00", "price_quantity": 10 })
}

#[laravel::test]
async fn people_who_neither_buy_nor_pay_see_no_purchases(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    for user in [&world.pharmacist, &world.cashier] {
        for path in [
            "suppliers",
            "purchase-orders",
            "goods-receipts",
            "purchase-invoices",
            "purchase-returns",
        ] {
            app.get(format!("/api/v1/{path}"))
                .acting_as(user)
                .await
                .assert_forbidden();
        }
    }

    Ok(())
}

#[laravel::test]
async fn an_order_arrives_in_parts_with_free_goods_and_is_never_stocked_twice(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let medicine = world.medicine(&app, "PARA").await;
    let (supplier, strip) = (
        world.supplier(&app, "Medi Traders").await,
        world.unit(medicine, "strip").await?,
    );
    let store = world.store(&world.asha.branch).await?;
    let order = json!({
        "supplier_id": supplier,
        "lines": [{ "medicine_id": medicine, "unit_id": strip, "quantity": 20, "unit_price": "40", "gst_rate": "12" }],
    });

    let created = world
        .send(&app, &world.buyer, "/purchase-orders", "po-1", order.clone())
        .await;
    created.assert_created();
    // Sent again, it's the same order. Changed, the key is refused...
    let again = world
        .send(&app, &world.buyer, "/purchase-orders", "po-1", order.clone())
        .await;
    assert_eq!(id(&again), id(&created));
    let mut changed = order;
    changed["lines"][0]["quantity"] = json!(21);
    world
        .send(&app, &world.buyer, "/purchase-orders", "po-1", changed)
        .await
        .assert_conflict();

    let list = app.get("/api/v1/purchase-orders").acting_as(&world.buyer).await;
    assert_eq!(list.json()["data"].as_array().unwrap().len(), 1);
    let line = list.json()["data"][0]["lines"][0]["id"].clone();
    // The storekeeper receives goods but doesn't see prices...
    let seen = app.get("/api/v1/purchase-orders").acting_as(&world.keeper).await;
    assert!(seen.json()["data"][0]["lines"][0].get("unit_price").is_none());

    let receipt = |quantity: i64, free: i64| {
        json!({
            "supplier_id": supplier, "purchase_order_id": id(&created), "location_id": store,
            "lines": [{ "purchase_order_item_id": line, "quantity": quantity, "free_quantity": free, "batch": batch("B1") }],
        })
    };
    world
        .send(&app, &world.keeper, "/goods-receipts", "grn-0", receipt(10, 1))
        .await
        .assert_unprocessable();
    let approve = async |user| {
        app.post(format!("/api/v1/purchase-orders/{}/decision", id(&created)))
            .acting_as(user)
            .json(json!({ "status": "approved" }))
            .await
    };
    approve(&world.buyer).await.assert_forbidden();
    approve(&world.manager).await.assert_no_content();

    let first = world
        .send(&app, &world.keeper, "/goods-receipts", "grn-1", receipt(10, 1))
        .await;
    first.assert_created();
    let post = async |receipt: i64| {
        app.post(format!("/api/v1/goods-receipts/{receipt}/decision"))
            .acting_as(&world.keeper)
            .json(json!({ "post": true }))
            .await
    };
    let batch_id = only_id("medicine_batches").await?;
    assert_eq!(world.on_hand(&world.asha.branch, batch_id, Bucket::Saleable).await?, 0);
    post(id(&first)).await.assert_no_content();
    post(id(&first)).await.assert_conflict();
    assert_eq!(
        world.on_hand(&world.asha.branch, batch_id, Bucket::Saleable).await?,
        110
    );
    // 10 strips at 40 bring 110 tablets, so each cost 400 / 110...
    app.assert_database_has(
        "cost_layers",
        json!({ "batch_id": batch_id, "unit_cost": "3.636364", "remaining": 110 }),
    )
    .await;

    world
        .send(&app, &world.keeper, "/goods-receipts", "grn-2", receipt(11, 0))
        .await
        .assert_unprocessable();
    let rest = world
        .send(&app, &world.keeper, "/goods-receipts", "grn-3", receipt(10, 0))
        .await;
    let rival = world
        .send(&app, &world.keeper, "/goods-receipts", "grn-4", receipt(10, 0))
        .await;
    post(id(&rest)).await.assert_no_content();
    // Both drafts fitted the order when written, but only one can be posted...
    post(id(&rival)).await.assert_unprocessable();
    assert_eq!(
        world.on_hand(&world.asha.branch, batch_id, Bucket::Saleable).await?,
        210
    );
    app.assert_database_has("purchase_orders", json!({ "id": id(&created), "status": "closed" }))
        .await;
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

#[laravel::test]
async fn an_invoice_matches_receipts_once_and_moves_no_stock(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let (receipt, _) = received(&app, &world).await?;
    let supplier = only_id("suppliers").await?;
    // 10 strips at 40 less 5 percent, plus 12 percent GST, come to 425.60...
    let enter = async |user, invoice_no: &str, total: &str, notes: Option<&str>| {
        app.post("/api/v1/purchase-invoices")
            .acting_as(user)
            .json(json!({
                "supplier_id": supplier, "invoice_no": invoice_no, "invoiced_on": "2026-12-01", "total": total,
                "receipt_ids": [receipt], "notes": notes,
            }))
            .await
    };
    app.travel_to("2026-12-28T06:00:00Z".parse::<laravel::time::Timestamp>()?);

    enter(&world.keeper, "INV-1", "426", None).await.assert_forbidden();
    enter(&world.buyer, "INV-1", "430", None).await.assert_unprocessable();
    enter(&world.buyer, "INV-1", "426", None).await.assert_created();
    app.assert_database_has(
        "purchase_invoices",
        json!({ "invoice_no": "INV-1", "taxable": "380.0000", "tax": "45.6000", "difference": "0.4000", "due_on": "2026-12-31" }),
    )
    .await;
    enter(&world.buyer, "INV-2", "426", None).await.assert_unprocessable();
    app.assert_database_count("stock_movements", 1).await;

    Ok(())
}

#[laravel::test]
async fn returns_never_exceed_the_receipt_in_goods_or_money(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let (receipt, batch_id) = received(&app, &world).await?;
    let (store, item) = (
        world.store(&world.asha.branch).await?,
        only_id("goods_receipt_items").await?,
    );
    let send_back = async |key: &str, quantity: i64| {
        let body = json!({
            "goods_receipt_id": receipt, "reason": "short expiry",
            "lines": [{ "goods_receipt_item_id": item, "location_id": store, "bucket": "saleable", "quantity": quantity }],
        });
        world.send(&app, &world.manager, "/purchase-returns", key, body).await
    };

    for key in ["one", "two", "three"] {
        send_back(key, 33).await.assert_created();
    }
    send_back("three", 33).await.assert_created();
    send_back("four", 12).await.assert_conflict();
    send_back("five", 11).await.assert_created();
    assert_eq!(world.on_hand(&world.asha.branch, batch_id, Bucket::Saleable).await?, 0);
    let credited = app.get("/api/v1/purchase-returns").acting_as(&world.buyer).await.json()["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            row["taxable"]
                .as_str()
                .unwrap()
                .parse::<laravel::numeric::Decimal>()
                .unwrap()
        })
        .fold(laravel::numeric::Decimal::from(0), |sum, amount| sum + amount);
    assert_eq!(credited, laravel::numeric::Decimal::from(380));
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    Ok(())
}

/// Receives 10 strips at 40 less 5 percent, with 1 strip free. Returns the receipt and the batch.
pub async fn received(app: &Application, world: &World) -> laravel::Result<(i64, i64)> {
    let medicine = world.medicine(app, "PARA").await;
    let supplier = world.supplier(app, "Medi Traders").await;
    let body = json!({
        "supplier_id": supplier, "location_id": world.store(&world.asha.branch).await?,
        "lines": [{
            "medicine_id": medicine, "unit_id": world.unit(medicine, "strip").await?, "quantity": 10,
            "free_quantity": 1, "unit_price": "40", "discount_percent": "5", "batch": batch("B1"),
        }],
    });
    let receipt = world.send(app, &world.keeper, "/goods-receipts", "direct", body).await;
    receipt.assert_created();
    app.post(format!("/api/v1/goods-receipts/{}/decision", id(&receipt)))
        .acting_as(&world.keeper)
        .json(json!({ "post": true }))
        .await
        .assert_no_content();

    Ok((id(&receipt), only_id("medicine_batches").await?))
}
