use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("held_sales", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.string("label").length(100);
            table.json("items");
            table.foreign_id("created_by").references("users").restrict_on_delete();
            // Its stock is free again after this...
            table.timestamp("expires_at");
            table.timestamp("created_at");
            table.index(["tenant_id", "branch_id", "expires_at"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
