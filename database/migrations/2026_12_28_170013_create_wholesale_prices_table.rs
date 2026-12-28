use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("wholesale_prices", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("medicine_id");
            // In base units, as is `price_quantity`...
            table.big_integer("min_quantity");
            table.decimal("price", 19, 4);
            table.big_integer("price_quantity");
            table.foreign_id("set_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.unique(["tenant_id", "medicine_id", "min_quantity"]);
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
