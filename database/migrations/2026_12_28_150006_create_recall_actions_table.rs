use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("recall_actions", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("recall_id");
            table.foreign_id("branch_id");
            table.string("note").length(500);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "recall_id"]).references("recalls", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
