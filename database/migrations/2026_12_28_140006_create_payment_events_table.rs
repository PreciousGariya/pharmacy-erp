use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("payment_events", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("payment_id");
            table.string("provider").length(30);
            table.string("event_id").length(100);
            table.string("outcome").length(30);
            table.timestamp("created_at");
            // Providers send the same event more than once...
            table.unique(["provider", "event_id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "payment_id"]).references("payments", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
