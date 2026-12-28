use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("schedule_policies", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.string("classification").length(30);
            table.boolean("allowed");
            table.boolean("needs_registration");
            table.boolean("needs_address");
            table.boolean("needs_scan");
            table.integer("valid_days").nullable();
            table.string("reference").length(500);
            table.date("effective_from");
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.index(["tenant_id", "branch_id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
