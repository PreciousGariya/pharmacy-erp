use laravel::Application;
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::MakesConsoleRequests;

db::migrations!(fn smoke_migrations = "tests/framework_smoke/migrations");

fn configure() -> ApplicationBuilder {
    app::testing::configure().with_migrations(smoke_migrations())
}

/// Each test runs in a transaction that rolls back.
pub fn isolated() -> Application {
    configure().refresh_database().create()
}

pub fn committed(suffix: &'static str) -> ApplicationBuilder {
    app::testing::committed(configure(), suffix)
}

pub async fn migrate_fresh(app: &Application) {
    app.command("migrate:fresh --force").await.assert_successful();
}

pub async fn insert_batch(tenant_id: i64, batch_no: &str) -> laravel::Result<i64> {
    db::query!("INSERT INTO smoke_batches (tenant_id, batch_no) VALUES ({tenant_id}, {batch_no})")
        .statement()
        .await?;

    let id = db::query!("SELECT id FROM smoke_batches WHERE tenant_id = {tenant_id} AND batch_no = {batch_no}")
        .scalar()
        .await?;

    Ok(id.expect("the batch was just inserted"))
}
