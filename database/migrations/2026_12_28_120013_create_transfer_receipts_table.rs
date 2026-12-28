use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("transfer_receipts", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("transfer_id");
            table.foreign_id("received_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "transfer_id"]).references("transfers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
