use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_events", |table| {
            table.id();
            // NULL when no tenant could be resolved, such as a failed sign-in...
            table.foreign_id("tenant_id").nullable().constrained().restrict_on_delete();
            table.foreign_id("branch_id").nullable();
            table.foreign_id("actor_user_id").nullable().references("users").restrict_on_delete();
            table.string("action").length(100);
            table.string("target_type").length(50).nullable();
            table.big_integer("target_id").nullable();
            table.json("details");
            table.string("request_id").length(128).nullable();
            table.string("ip_address").length(45).nullable();
            table.timestamp("created_at");

            table.index(["tenant_id", "id"]);
        })
        .await
}
