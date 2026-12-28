use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sale_return_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("sale_return_id");
            table.foreign_id("sale_item_id");
            table.string("bucket").length(20);
            table.big_integer("quantity");
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            table.decimal("total", 19, 4);
            table.decimal("cost", 19, 4);
            table.check("sale_return_items_quantity_check", col("quantity").ge(1));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "sale_return_id"]).references("sale_returns", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "sale_item_id"]).references("sale_items", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
