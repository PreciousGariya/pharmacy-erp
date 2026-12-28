use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("smoke_batches", |table| {
            table.id();
            table.foreign_id("tenant_id");
            table.string("batch_no");
            table.unique(["tenant_id", "batch_no"]);
            // Lets child tables reference a batch together with its tenant...
            table.unique(["tenant_id", "id"]);
        })
        .await
}
