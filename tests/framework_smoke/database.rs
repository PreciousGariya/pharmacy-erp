use laravel::db::{self, col};
use laravel::numeric::Decimal;
use laravel::task;
use laravel::testing::prelude::*;

use crate::support::{committed, insert_batch, isolated, migrate_fresh};

async fn insert_balance(tenant_id: i64, batch_id: i64, quantity: i64, unit_cost: &Decimal) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO smoke_balances (tenant_id, batch_id, quantity, unit_cost)
         VALUES ({tenant_id}, {batch_id}, {quantity}, {unit_cost})"
    )
    .statement()
    .await?;

    Ok(())
}

#[laravel::test(app = isolated)]
async fn migrations_enforce_constraints_and_exact_decimals(_app: Application) -> laravel::Result<()> {
    let version = db::query!("SELECT VERSION()")
        .scalar::<String>()
        .await?
        .unwrap_or_default();
    assert!(version.starts_with("8.4"), "expected MySQL 8.4, got {version}");

    let batch = insert_batch(1, "B-1").await?;
    let cost: Decimal = "123456789012345.6789".parse()?;
    insert_balance(1, batch, 5, &cost).await?;

    let stored: Option<Decimal> = db::query!("SELECT unit_cost FROM smoke_balances").scalar().await?;
    assert_eq!(stored, Some(cost.clone()));

    let negative = insert_balance(1, batch, -1, &cost).await.unwrap_err();
    assert!(
        format!("{negative:?}").contains("smoke_balances_quantity_check"),
        "{negative:?}"
    );

    let cross_tenant = insert_balance(2, batch, 1, &cost).await.unwrap_err();
    assert!(
        format!("{cross_tenant:?}").contains("foreign key constraint"),
        "{cross_tenant:?}"
    );

    Ok(())
}

fn race_app() -> Application {
    committed("race").create()
}

#[laravel::test(app = race_app)]
async fn a_failed_transaction_leaves_nothing_and_the_last_unit_sells_once(app: Application) -> laravel::Result<()> {
    migrate_fresh(&app).await;

    let failed: laravel::Result<()> = db::transaction(async |_| {
        insert_batch(1, "ROLLED-BACK").await?;
        Err(laravel::Error::msg("stop"))
    })
    .await;
    assert!(failed.is_err());
    app.assert_database_empty("smoke_batches").await;

    let batch = insert_batch(1, "B-1").await?;
    insert_balance(1, batch, 1, &Decimal::from(10)).await?;

    let sales = task::map(0..8, 8, async |_| sell_one(batch).await).await?;
    assert_eq!(sales.iter().filter(|&&sold| sold).count(), 1);
    app.assert_database_has("smoke_balances", json!({ "batch_id": batch, "quantity": 0 }))
        .await;

    Ok(())
}

/// Reads under a row lock, then writes the value it read, so without the lock every sale succeeds.
async fn sell_one(batch: i64) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let quantity: i64 = db::table("smoke_balances")
            .filter(col("batch_id").eq(batch))
            .lock_for_update()
            .value("quantity")
            .await?
            .unwrap_or_default();

        task::sleep(50.milliseconds()).await;

        if quantity < 1 {
            return Ok(false);
        }

        let left = quantity - 1;
        db::query!("UPDATE smoke_balances SET quantity = {left} WHERE batch_id = {batch}")
            .statement()
            .await?;

        Ok(true)
    })
    .await
}
