use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("idempotency_keys", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            table.string("operation").length(50);
            table.string("key").length(100);
            // SHA-256 of the request, to refuse the same key with another request...
            table.string("request_hash").length(64);
            table.big_integer("result_id").nullable();
            table.timestamp("created_at");
            table.unique(["tenant_id", "user_id", "operation", "key"]);
            
            table.unique(["tenant_id", "id"]);
        })
        .await
}
