use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("online_order_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("online_order_id");
            table.foreign_id("medicine_id");
            table.foreign_id("unit_id").references("medicine_units").restrict_on_delete();
            table.string("unit_name").length(50);
            table.big_integer("unit_quantity");
            // Packs, not base units...
            table.integer("quantity");
            table.unique(["online_order_id", "medicine_id", "unit_id"]);
            table.foreign(["tenant_id", "online_order_id"]).references("online_orders", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
