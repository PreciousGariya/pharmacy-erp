use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sale_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("sale_id");
            // Lines sold from several batches share the number of the cart line...
            table.integer("line");
            table.foreign_id("medicine_id");
            table.foreign_id("batch_id");
            table.foreign_id("location_id");
            table.string("medicine_name");
            table.string("hsn_code").length(20).nullable();
            table.string("classification").length(30);
            table.string("unit_name").length(50);
            table.big_integer("unit_quantity");
            // Base units...
            table.big_integer("quantity");
            table.big_integer("returned");
            // For `price_quantity` base units, with GST...
            table.decimal("mrp", 19, 4);
            table.decimal("price", 19, 4);
            table.big_integer("price_quantity");
            table.decimal("discount_percent", 5, 2);
            table.decimal("gst_rate", 5, 2);
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            table.decimal("total", 19, 4);
            // What the goods had cost...
            table.decimal("cost", 19, 4);
            // Why another batch than the first to expire was sold...
            table.string("batch_reason").length(255).nullable();
            table.check("sale_items_quantity_check", col("quantity").ge(1));
            table.check("sale_items_returned_check", col("returned").ge(0));
            table.check("sale_items_limit_check", col("returned").le(col("quantity")));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "sale_id"]).references("sales", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "location_id"]).references("locations", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
