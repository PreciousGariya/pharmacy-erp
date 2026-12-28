use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("transfer_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("transfer_id");
            table.foreign_id("medicine_id");
            // In base units...
            table.big_integer("quantity");
            table.unique(["transfer_id", "medicine_id"]);
            table.check("transfer_items_quantity_check", col("quantity").ge(1));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "transfer_id"]).references("transfers", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
