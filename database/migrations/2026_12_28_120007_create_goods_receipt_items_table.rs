use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("goods_receipt_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("goods_receipt_id");
            table.foreign_id("purchase_order_item_id").nullable();
            table.foreign_id("medicine_id");
            // The pack as it was on the day. `quantity` counts packs...
            table.string("unit_name").length(50);
            table.big_integer("unit_quantity");
            table.big_integer("quantity");
            table.big_integer("free_quantity");
            table.foreign_id("batch_id");
            table.decimal("unit_price", 19, 4);
            table.decimal("discount_percent", 5, 2);
            table.decimal("gst_rate", 5, 2);
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            // The taxable amount spread over paid and free goods, for one base unit...
            table.decimal("unit_cost", 19, 6);
            // In base units...
            table.big_integer("returned");
            table.check("goods_receipt_items_quantity_check", col("quantity").ge(0));
            table.check("goods_receipt_items_free_quantity_check", col("free_quantity").ge(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "goods_receipt_id"]).references("goods_receipts", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "purchase_order_item_id"]).references("purchase_order_items", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
