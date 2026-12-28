use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("integration_outbox", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("integration_id");
            table.big_integer("sequence");
            table.string("type").length(50);
            table.json("payload");
            table.timestamp("created_at");
            table.unique(["integration_id", "sequence"]);
            table.foreign(["tenant_id", "integration_id"]).references("integrations", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
