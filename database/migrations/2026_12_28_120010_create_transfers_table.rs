use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("transfers", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("from_branch_id");
            table.foreign_id("to_branch_id");
            table.string("number").length(50);
            table.string("status").length(20);
            table.string("notes").length(500).nullable();
            table.foreign_id("requested_by").references("users").restrict_on_delete();
            table.foreign_id("decided_by").nullable().references("users").restrict_on_delete();
            table.foreign_id("dispatched_by").nullable().references("users").restrict_on_delete();
            table.foreign_id("closed_by").nullable().references("users").restrict_on_delete();
            table.string("close_reason").length(500).nullable();
            table.timestamps();
            table.unique(["to_branch_id", "number"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "from_branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "to_branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
