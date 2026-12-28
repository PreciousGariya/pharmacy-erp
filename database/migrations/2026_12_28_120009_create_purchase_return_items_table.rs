use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("purchase_return_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("purchase_return_id");
            table.foreign_id("goods_receipt_item_id");
            // In base units...
            table.big_integer("quantity");
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            // What the returned stock had cost, which can differ from the credit...
            table.decimal("cost", 19, 4);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "purchase_return_id"]).references("purchase_returns", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "goods_receipt_item_id"]).references("goods_receipt_items", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
