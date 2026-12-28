use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sale_returns", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("sale_id");
            table.string("number").length(16);
            table.date("returned_on");
            table.string("reason").length(500);
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            table.decimal("total", 19, 4);
            table.foreign_id("posted_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.unique(["tenant_id", "number"]);
            table.index(["tenant_id", "branch_id", "id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "sale_id"]).references("sales", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
