use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("purchase_orders", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("supplier_id");
            table.string("number").length(50);
            table.string("status").length(20);
            table.string("notes").length(500).nullable();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.foreign_id("decided_by").nullable().references("users").restrict_on_delete();
            table.timestamps();
            table.unique(["branch_id", "number"]);
            table.index(["tenant_id", "branch_id", "id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "supplier_id"]).references("suppliers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
