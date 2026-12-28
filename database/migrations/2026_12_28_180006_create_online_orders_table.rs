use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("online_orders", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.string("number").length(30);
            // SHA-256 of the customer's key and of what they asked for...
            table.string("token_hash").length(64).unique();
            table.string("request_hash").length(64);
            table.string("status").length(20);
            table.string("name");
            table.string("phone").length(30);
            table.decimal("estimate", 19, 4);
            table.string("reason").length(500).nullable();
            table.foreign_id("decided_by").nullable().references("users").restrict_on_delete();
            table.timestamp("decided_at").nullable();
            table.timestamp("expires_at");
            table.foreign_id("sale_id").nullable();
            table.timestamp("created_at");
            table.timestamp("updated_at");
            table.unique(["branch_id", "number"]);
            table.unique(["tenant_id", "id"]);
            table.index(["tenant_id", "branch_id", "status", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "sale_id"]).references("sales", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
