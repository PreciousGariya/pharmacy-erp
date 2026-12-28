use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("transfer_lots", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("transfer_id");
            table.foreign_id("batch_id");
            table.big_integer("quantity");
            table.decimal("unit_cost", 19, 6);
            // Stock is in transit while `received` is below `quantity`...
            table.big_integer("received");
            table.check("transfer_lots_received_check", col("received").le(col("quantity")));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "transfer_id"]).references("transfers", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
