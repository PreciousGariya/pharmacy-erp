use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("purchase_returns", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("supplier_id");
            table.foreign_id("goods_receipt_id");
            table.string("number").length(50);
            table.string("reason").length(500);
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            table.decimal("total", 19, 4);
            table.foreign_id("posted_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.unique(["branch_id", "number"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "supplier_id"]).references("suppliers", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "goods_receipt_id"]).references("goods_receipts", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
