use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("purchase_order_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("purchase_order_id");
            table.foreign_id("medicine_id");
            // The pack as it was on the day. `quantity` counts packs...
            table.string("unit_name").length(50);
            table.big_integer("unit_quantity");
            table.big_integer("quantity");
            table.decimal("unit_price", 19, 4);
            table.decimal("discount_percent", 5, 2);
            table.decimal("gst_rate", 5, 2);
            // In base units, without free goods...
            table.big_integer("received");
            table.check("purchase_order_items_quantity_check", col("quantity").ge(1));
            table.check("purchase_order_items_received_check", col("received").ge(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "purchase_order_id"]).references("purchase_orders", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
