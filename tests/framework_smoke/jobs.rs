use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::testing::prelude::*;

use crate::support::{committed, insert_batch, migrate_fresh};

#[derive(Queueable)]
struct RecordBatch {
    tenant_id: i64,
    batch_no: String,
}

#[job]
impl RecordBatch {
    async fn handle(self) -> laravel::Result<()> {
        insert_batch(self.tenant_id, &self.batch_no).await?;

        Ok(())
    }
}

fn jobs_app() -> Application {
    committed("jobs").with_env("QUEUE_CONNECTION", "database").create()
}

#[laravel::test(app = jobs_app)]
async fn a_worker_runs_only_jobs_whose_transaction_committed(app: Application) -> laravel::Result<()> {
    migrate_fresh(&app).await;

    let failed: laravel::Result<()> = db::transaction(async |_| {
        dispatch("ROLLED-BACK").await?;
        Err(laravel::Error::msg("stop"))
    })
    .await;
    assert!(failed.is_err());
    app.assert_database_empty("jobs").await;

    db::transaction(async |_| dispatch("COMMITTED").await).await?;
    app.assert_database_count("jobs", 1).await;
    app.assert_database_empty("smoke_batches").await;

    app.command("queue:work --stop-when-empty").await.assert_successful();

    app.assert_database_empty("jobs").await;
    app.assert_database_empty("failed_jobs").await;
    app.assert_database_count("smoke_batches", 1).await;
    app.assert_database_has("smoke_batches", json!({ "tenant_id": 7, "batch_no": "COMMITTED" }))
        .await;

    Ok(())
}

async fn dispatch(batch_no: &str) -> laravel::Result<()> {
    RecordBatch {
        tenant_id: 7,
        batch_no: batch_no.to_owned(),
    }
    .dispatch()
    .await?;

    Ok(())
}
