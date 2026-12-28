use app::modules::batches::BatchStatus;
use app::modules::inventory::{
    Bucket, MovementKind, Place, issue, lock_medicines, pick, reconcile, release, reserve, saleable_lots,
};
use app::modules::users::User;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use serde_json::Value;

use crate::world::{World, id};

const TODAY: laravel::time::civil::Date = date(2026, 12, 28);

#[laravel::test]
async fn stock_changes_only_when_someone_else_approves(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "PARA").await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    let store = world.store(&world.asha.branch).await?;
    let submit = async |user, kind: &str, line: Value| {
        app.post("/api/v1/inventory/adjustments")
            .acting_as(user)
            .json(json!({ "kind": kind, "location_id": store, "reason": "test", "lines": [line] }))
            .await
    };
    let decide = async |user, id: i64, approve: bool| {
        app.post(format!("/api/v1/inventory/adjustments/{id}/decision"))
            .acting_as(user)
            .json(json!({ "approve": approve }))
            .await
    };
    let on_hand = async || world.on_hand(&world.asha.branch, batch, Bucket::Saleable).await;

    submit(
        &world.keeper,
        "opening",
        json!({ "batch_id": batch, "bucket": "saleable", "quantity": 23 }),
    )
    .await
    .assert_unprocessable();
    let opening = submit(
        &world.keeper,
        "opening",
        json!({ "batch_id": batch, "bucket": "saleable", "quantity": 23, "unit_cost": "2.345678" }),
    )
    .await;
    opening.assert_created();
    assert_eq!(on_hand().await?, 0);
    decide(&world.keeper, id(&opening), true).await.assert_forbidden();
    decide(&world.manager, id(&opening), true).await.assert_no_content();
    decide(&world.manager, id(&opening), true).await.assert_conflict();
    assert_eq!(on_hand().await?, 23);

    // Three tablets leave between the count and its approval. The count found two missing...
    let count = submit(
        &world.keeper,
        "count",
        json!({ "batch_id": batch, "bucket": "saleable", "quantity": 21 }),
    )
    .await;
    count.assert_created();
    db::transaction(async |_| {
        lock_medicines(world.tenant_id(), &[medicine_id]).await?;
        let place = Place {
            branch_id: world.asha.branch.id,
            location_id: store,
            batch_id: batch,
            bucket: Bucket::Saleable,
        };
        issue(&world.source(MovementKind::Adjustment, "test_sale", 1), place, 3).await
    })
    .await?;
    decide(&world.manager, id(&count), true).await.assert_no_content();
    assert_eq!(on_hand().await?, 18);

    let too_much = submit(
        &world.keeper,
        "correction",
        json!({ "batch_id": batch, "bucket": "saleable", "quantity": -19 }),
    )
    .await;
    decide(&world.manager, id(&too_much), true).await.assert_conflict();
    decide(&world.manager, id(&too_much), false).await.assert_no_content();
    assert_eq!(on_hand().await?, 18);
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    // A cost only shows to those who may see it...
    let path = format!("/api/v1/inventory/movements?batch_id={batch}");
    let seen = app.get(&path).acting_as(&world.manager).await;
    assert_eq!(seen.json()["data"][2]["unit_cost"], "2.345678");
    let hidden = app.get(&path).acting_as(&world.keeper).await;
    assert!(hidden.json()["data"][2].get("unit_cost").is_none());

    Ok(())
}

#[laravel::test]
async fn only_eligible_stock_sells_and_the_first_expiry_goes_first(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "PARA").await;
    let later = world.batch(&app, medicine_id, "LATER", "12/2030").await;
    let last_day = world.batch(&app, medicine_id, "LASTDAY", "28/12/2026").await;
    let expired = world.batch(&app, medicine_id, "EXPIRED", "27/12/2026").await;
    let held = world.batch(&app, medicine_id, "HELD", "01/2027").await;
    let recalled = world.batch(&app, medicine_id, "RECALLED", "01/2027").await;
    for batch in [later, last_day, expired, recalled] {
        world.stock(medicine_id, batch, Bucket::Saleable, 10).await?;
    }
    world.stock(medicine_id, held, Bucket::Quarantine, 10).await?;
    app.patch(format!("/api/v1/batches/{recalled}"))
        .acting_as(&world.manager)
        .json(json!({ "status": "recalled", "reason": "maker's notice" }))
        .await
        .assert_ok()
        .assert_json_path("data.status", json!(BatchStatus::Recalled));

    let (tenant_id, branch_id) = (world.tenant_id(), world.asha.branch.id);
    let lots = async |own| saleable_lots(tenant_id, branch_id, &[medicine_id], TODAY, own).await;
    let mut all = lots(None).await?;
    assert_eq!(
        all.iter().map(|lot| lot.batch_id).collect::<Vec<_>>(),
        [last_day, later]
    );

    // Reserved stock is there only for the document that reserved it, and only until it expires...
    let picked = pick(&mut all, medicine_id, None, 12).unwrap();
    reserve(
        tenant_id,
        branch_id,
        ("hold", 1),
        &picked,
        laravel::now().plus(10.minutes()).timestamp(),
    )
    .await?;
    let sum = |lots: Vec<app::modules::inventory::Lot>| lots.iter().map(|lot| lot.available).sum::<i64>();
    assert_eq!(sum(lots(None).await?), 8);
    assert_eq!(sum(lots(Some(("hold", 1))).await?), 20);
    release(tenant_id, ("hold", 1)).await?;
    reserve(
        tenant_id,
        branch_id,
        ("hold", 1),
        &picked,
        laravel::now().minus(1.minutes()).timestamp(),
    )
    .await?;
    assert_eq!(sum(lots(None).await?), 20);

    Ok(())
}

#[laravel::test]
async fn held_stock_needs_an_approver_and_other_tenants_stock_doesnt_exist(app: Application) -> laravel::Result<()> {
    let (world, other) = (World::new("asha").await?, World::new("birch").await?);
    let medicine_id = world.medicine(&app, "PARA").await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 10).await?;
    let store = world.store(&world.asha.branch).await?;
    let shift = async |user, from: &str, to: &str, quantity: i64| {
        app.post("/api/v1/inventory/moves")
            .acting_as(user)
            .json(json!({
                "batch_id": batch, "from_location_id": store, "to_location_id": store,
                "from_bucket": from, "to_bucket": to, "quantity": quantity, "reason": "broken seal",
            }))
            .await
    };

    shift(&world.keeper, "saleable", "quarantine", 11)
        .await
        .assert_conflict();
    shift(&world.keeper, "saleable", "quarantine", 4)
        .await
        .assert_no_content();
    shift(&world.keeper, "quarantine", "saleable", 4)
        .await
        .assert_forbidden();
    shift(&world.manager, "quarantine", "saleable", 1)
        .await
        .assert_no_content();
    assert_eq!(reconcile(world.tenant_id()).await?, []);

    shift(&other.keeper, "saleable", "damaged", 1).await.assert_not_found();
    app.get(format!("/api/v1/medicines/{medicine_id}"))
        .acting_as(&other.manager)
        .await
        .assert_not_found();
    app.get("/api/v1/inventory/balances")
        .acting_as(&other.manager)
        .await
        .assert_ok()
        .assert_json_path("data", json!([]));
    app.get("/api/v1/inventory/balances")
        .acting_as(&world.cashier)
        .await
        .assert_forbidden();

    Ok(())
}

fn race_app() -> Application {
    app::testing::committed(app::testing::configure(), "stock_race").create()
}

#[laravel::test(app = race_app)]
async fn the_last_tablet_sells_once(app: Application) -> laravel::Result<()> {
    app.command("migrate:fresh --force").await.assert_successful();
    let world = World::new("asha").await?;
    let medicine_id = world.medicine(&app, "PARA").await;
    let batch = world.batch(&app, medicine_id, "B1", "12/2030").await;
    world.stock(medicine_id, batch, Bucket::Saleable, 3).await?;
    let (tenant_id, branch_id) = (world.tenant_id(), world.asha.branch.id);

    let sold = task::map(1..=8, 8, async |sale: i64| {
        db::transaction(async |_| {
            lock_medicines(tenant_id, &[medicine_id]).await?;
            let mut lots = saleable_lots(tenant_id, branch_id, &[medicine_id], TODAY, None).await?;
            let Some(picked) = pick(&mut lots, medicine_id, None, 1) else {
                return Ok(false);
            };
            for (lot, quantity) in picked {
                let place = Place {
                    branch_id,
                    location_id: lot.location_id,
                    batch_id: lot.batch_id,
                    bucket: Bucket::Saleable,
                };
                issue(&world.source(MovementKind::Adjustment, "race", sale), place, quantity).await?;
            }

            Ok(true)
        })
        .await
    })
    .await?;

    assert_eq!(sold.iter().filter(|&&sold| sold).count(), 3);
    assert_eq!(world.on_hand(&world.asha.branch, batch, Bucket::Saleable).await?, 0);
    assert_eq!(reconcile(tenant_id).await?, []);

    Ok(())
}

const STOCK_TEMPLATE: &str = include_str!("../../frontend/public/opening-stock-template.csv");

async fn upload(app: &Application, user: &User, path: &str, key: &str, file: impl Into<Vec<u8>>) -> TestResponse {
    app.post(format!("/api/v1/inventory/opening-stock/{path}"))
        .acting_as(user)
        .header("idempotency-key", format!("test-key-{key}"))
        .attach("file", Attachment::from_data(file.into(), "stock.csv"))
        .await
}

#[laravel::test]
async fn an_opening_stock_file_waits_for_approval_and_counts_once(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    app.post("/api/v1/medicines/imports")
        .acting_as(&world.manager)
        .header("idempotency-key", "test-key-medicines")
        .attach(
            "file",
            Attachment::from_data(
                include_bytes!("../../frontend/public/medicine-import-template.csv").to_vec(),
                "medicines.csv",
            ),
        )
        .await
        .assert_created();
    let place = format!("?location_id={}", world.store(&world.asha.branch).await?);
    let (preview, import) = (format!("import-preview{place}"), format!("imports{place}"));

    upload(&app, &world.keeper, &preview, "unused", STOCK_TEMPLATE)
        .await
        .assert_ok()
        .assert_json_path("data.problem_count", 0)
        .assert_json_path("data.count", 3)
        // 1204 tablets at 2.15, 24 bottles at 42 and 20 tablets at 2.15...
        .assert_json_path("data.value", "3639.60")
        .assert_json_path("data.sample.0.quantity", 1204)
        // The barcode says which pack...
        .assert_json_path("data.sample.1.pack", "bottle");
    assert_eq!(db::table("medicine_batches").count().await?, 0);

    let first = upload(&app, &world.keeper, &import, "once", STOCK_TEMPLATE).await;
    first.assert_created();
    let submission = id(&first);
    assert_eq!(
        id(&upload(&app, &world.keeper, &import, "once", STOCK_TEMPLATE).await),
        submission
    );
    // As a new command it would double the stock...
    let refused = upload(&app, &world.keeper, &import, "again", STOCK_TEMPLATE).await;
    refused.assert_unprocessable();
    assert!(
        refused.json()["field_errors"]["file"][0]
            .as_str()
            .unwrap()
            .contains("already has opening stock")
    );
    assert_eq!(db::table("stock_adjustments").count().await?, 1);
    assert_eq!(db::table("stock_balances").count().await?, 0);

    let decide = async |user: &User| {
        app.post(format!("/api/v1/inventory/adjustments/{submission}/decision"))
            .acting_as(user)
            .json(json!({ "approve": true }))
            .await
    };
    decide(&world.manager).await.assert_no_content();
    let batch = async |number: &str| -> laravel::Result<i64> {
        Ok(db::query!("SELECT id FROM medicine_batches WHERE batch_no = {number}")
            .scalar::<i64>()
            .await?
            .unwrap())
    };
    let branch = &world.asha.branch;
    assert_eq!(
        world.on_hand(branch, batch("EXB101").await?, Bucket::Saleable).await?,
        1204
    );
    assert_eq!(
        world.on_hand(branch, batch("EXB202").await?, Bucket::Saleable).await?,
        24
    );
    assert_eq!(
        world.on_hand(branch, batch("EXB099").await?, Bucket::Damaged).await?,
        20
    );
    app.get(format!("/api/v1/inventory/adjustments/{submission}/lines"))
        .acting_as(&world.keeper)
        .await
        .assert_ok()
        .assert_json_path("data.2.quantity", 20);
    assert!(reconcile(world.tenant_id()).await?.is_empty());

    // Another tenant sees neither the submission nor the location, and a cashier may not add stock...
    let birch = World::new("birch").await?;
    app.get(format!("/api/v1/inventory/adjustments/{submission}/lines"))
        .acting_as(&birch.keeper)
        .await
        .assert_not_found();
    upload(&app, &birch.keeper, &preview, "unused", STOCK_TEMPLATE)
        .await
        .assert_unprocessable();
    upload(&app, &world.cashier, &import, "cashier", STOCK_TEMPLATE)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn one_wrong_line_stops_the_whole_opening_stock(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let para = world.medicine(&app, "PARA").await;
    world.medicine(&app, "IBU").await;
    world.batch(&app, para, "OLD", "12/2030").await;
    let place = format!("?location_id={}", world.store(&world.asha.branch).await?);
    let file = "SKU,Barcode,Pack,Batch no,Expiry,Quantity,Loose,Cost,MRP,Price,State\r\n\
        PARA,,strip,GOOD,Aug-30,3,4,21.5,50,45,\r\n\
        PARA,,,NOPACK,08/2030,3,,21.5,50,,\r\n\
        NONE,,strip,X,08/2030,3,,21.5,50,,\r\n\
        PARA,890IBU,strip,X,08/2030,3,,21.5,50,,\r\n\
        PARA,,strip,OLD,11/2030,3,,21.5,50,,\r\n\
        PARA,,strip,good,08/2030,3,,21.5,50,,\r\n\
        PARA,,strip,GOOD,08/2030,3,,21.5,51,,damaged\r\n\
        PARA,,strip,A,soon,0,,-1,50,,\r\n\
        PARA,,strip,B,08/2030,1.5,,,50,51,shelf\r\n\
        PARA,,strip,,08/2030,1,,2,50,,\r\n\
        ,890PARA,,LAST,08/2030,1,,2,50,,\r\n";
    let preview = upload(&app, &world.keeper, &format!("import-preview{place}"), "unused", file).await;
    preview.assert_ok().assert_json_path("data.count", 11);
    let mut found: Vec<_> = preview.json()["data"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            (
                problem["line"].as_u64().unwrap(),
                problem["column"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    found.sort();
    let expected = [
        (3, "pack"),
        (4, "sku"),
        (5, "barcode"),
        (6, "batch_no"),
        (7, "batch_no"),
        (8, "batch_no"),
        (9, "cost"),
        (9, "expiry"),
        (9, "quantity"),
        (10, "cost"),
        (10, "price"),
        (10, "quantity"),
        (10, "state"),
        (11, "batch_no"),
    ]
    .map(|(line, column)| (line, column.to_owned()));
    assert_eq!(found, expected);

    upload(&app, &world.keeper, &format!("imports{place}"), "wrong", file)
        .await
        .assert_unprocessable();
    assert_eq!(db::table("medicine_batches").count().await?, 1);
    assert_eq!(db::table("stock_adjustments").count().await?, 0);

    Ok(())
}

#[laravel::test]
#[ignore = "measures the largest file"]
async fn the_largest_opening_stock_is_quick(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let mut medicines = "sku,name,form,classification,gst_rate,base_unit,pack_1,pack_1_quantity\n".to_owned();
    let mut stock = "sku,pack,batch_no,expiry,quantity,cost,mrp\n".to_owned();
    for n in 0..2000 {
        medicines += &format!("M{n},Medicine {n},tablet,over_the_counter,12,tablet,strip,10\n");
        stock += &format!("M{n},strip,B{n},08/2030,50,21.5,30\n");
    }
    app.post("/api/v1/medicines/imports")
        .acting_as(&world.manager)
        .header("idempotency-key", "test-key-medicines")
        .attach("file", Attachment::from_data(medicines.into_bytes(), "medicines.csv"))
        .await
        .assert_created();
    let place = format!("?location_id={}", world.store(&world.asha.branch).await?);
    let mut submission = 0;
    for path in ["import-preview", "imports"] {
        let started = std::time::Instant::now();
        let done = upload(&app, &world.keeper, &format!("{path}{place}"), "large", stock.clone()).await;
        assert!(done.status().is_success());
        submission = done.json()["data"]["id"].as_i64().unwrap_or(0);
        println!("{path}: {:?}", started.elapsed());
    }
    let started = std::time::Instant::now();
    app.post(format!("/api/v1/inventory/adjustments/{submission}/decision"))
        .acting_as(&world.manager)
        .json(json!({ "approve": true }))
        .await
        .assert_no_content();
    println!("approval: {:?}", started.elapsed());

    Ok(())
}
