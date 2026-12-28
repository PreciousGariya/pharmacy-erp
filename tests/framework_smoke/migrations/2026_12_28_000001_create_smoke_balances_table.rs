use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("smoke_balances", |table| {
            table.id();
            table.foreign_id("tenant_id");
            table.foreign_id("batch_id");
            table.big_integer("quantity");
            table.decimal("unit_cost", 19, 4);
            table
                .foreign(["tenant_id", "batch_id"])
                .references("smoke_batches", ["tenant_id", "id"])
                .restrict_on_delete();
            table.check("smoke_balances_quantity_check", col("quantity").ge(0));
        })
        .await
}
