use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("integration_events", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("integration_id");
            table.string("event_id").length(100);
            table.string("type").length(50);
            table.string("sha256").length(64);
            table.json("result").nullable();
            table.timestamp("created_at");
            table.unique(["integration_id", "event_id"]);
            table.foreign(["tenant_id", "integration_id"]).references("integrations", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
