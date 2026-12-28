use app::modules::inventory::{Bucket, reconcile};
use laravel::testing::prelude::*;

use crate::world::{World, id};

#[laravel::test]
async fn goods_arrive_once_and_belong_to_nobody_on_the_way(app: Application) -> laravel::Result<()> {
    let world = World::new("asha").await?;
    let north = world.asha.add_branch("NORTH").await?;
    let (north_keeper, _) = world.asha.member("Storekeeper", Some(&north)).await?;
    let (north_store, medicine) = (world.store(&north).await?, world.medicine(&app, "PARA").await);
    let (first, second) = (
        world.batch(&app, medicine, "SOON", "06/2030").await,
        world.batch(&app, medicine, "LATER", "12/2030").await,
    );
    for batch in [first, second] {
        world.stock(medicine, batch, Bucket::Saleable, 30).await?;
    }

    let request = json!({
        "from_branch_id": world.asha.branch.id, "items": [{ "medicine_id": medicine, "quantity": 40 }],
    });
    let transfer = id(&world.send(&app, &north_keeper, "/transfers", "request", request).await);
    let act = async |user, step: &str, body| {
        app.post(format!("/api/v1/transfers/{transfer}/{step}"))
            .acting_as(user)
            .json(body)
            .await
    };
    act(&world.keeper, "dispatch", json!({})).await.assert_conflict();
    act(&world.keeper, "decision", json!({ "approve": true }))
        .await
        .assert_forbidden();
    act(&world.manager, "decision", json!({ "approve": true }))
        .await
        .assert_no_content();
    act(&north_keeper, "dispatch", json!({})).await.assert_forbidden();
    act(&world.keeper, "dispatch", json!({})).await.assert_no_content();
    act(&world.keeper, "dispatch", json!({})).await.assert_conflict();

    // First expiry goes first. In transit, neither branch has it...
    assert_eq!(world.on_hand(&world.asha.branch, first, Bucket::Saleable).await?, 0);
    assert_eq!(world.on_hand(&world.asha.branch, second, Bucket::Saleable).await?, 20);
    assert_eq!(world.on_hand(&north, first, Bucket::Saleable).await?, 0);

    let lots = app.get("/api/v1/transfers").acting_as(&north_keeper).await.json()["data"][0]["lots"].clone();
    let (soon, later) = (lots[0]["id"].clone(), lots[1]["id"].clone());
    let arrive = async |user, key: &str, lot, quantity: i64, bucket: &str| {
        let body = json!({
            "location_id": north_store, "lots": [{ "lot_id": lot, "quantity": quantity, "bucket": bucket }],
        });
        world
            .send(&app, user, &format!("/transfers/{transfer}/receipts"), key, body)
            .await
    };
    arrive(&world.keeper, "wrong-branch", &soon, 1, "saleable")
        .await
        .assert_forbidden();
    arrive(&north_keeper, "part", &soon, 25, "saleable")
        .await
        .assert_created();
    arrive(&north_keeper, "part", &soon, 25, "saleable")
        .await
        .assert_created();
    assert_eq!(world.on_hand(&north, first, Bucket::Saleable).await?, 25);
    arrive(&north_keeper, "too-much", &soon, 6, "saleable")
        .await
        .assert_conflict();
    arrive(&north_keeper, "broken", &soon, 5, "damaged")
        .await
        .assert_created();
    app.assert_database_has("transfers", json!({ "id": transfer, "status": "dispatched" }))
        .await;
    arrive(&north_keeper, "rest", &later, 9, "saleable")
        .await
        .assert_created();

    act(&north_keeper, "close", json!({ "reason": "lost" }))
        .await
        .assert_forbidden();
    act(&world.manager, "close", json!({ "reason": "one tablet lost" }))
        .await
        .assert_no_content();
    arrive(&north_keeper, "late", &later, 1, "saleable")
        .await
        .assert_conflict();
    assert_eq!(reconcile(world.tenant_id()).await?, []);
    // Its cost travelled with it...
    app.assert_database_has(
        "cost_layers",
        json!({ "branch_id": north.id, "batch_id": second, "unit_cost": "2.500000", "quantity": 9 }),
    )
    .await;

    Ok(())
}
