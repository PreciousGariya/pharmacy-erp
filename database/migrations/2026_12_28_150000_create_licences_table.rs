use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("licences", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.string("kind").length(100);
            table.string("number").length(100);
            table.string("authority").length(255).nullable();
            table.date("valid_from");
            // NULL for one without an end...
            table.date("valid_until").nullable();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.foreign_id("withdrawn_by").nullable().references("users").restrict_on_delete();
            table.timestamp("withdrawn_at").nullable();
            table.string("withdrawn_reason").length(500).nullable();
            table.index(["tenant_id", "branch_id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
