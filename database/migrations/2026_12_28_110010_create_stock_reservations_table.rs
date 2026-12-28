use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stock_reservations", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("location_id");
            table.foreign(["tenant_id", "branch_id", "location_id"]).references("locations", ["tenant_id", "branch_id", "id"]).restrict_on_delete();
            table.foreign_id("batch_id");
            table.big_integer("quantity");
            table.string("reference_type").length(30);
            table.big_integer("reference_id");
            table.timestamp("expires_at");
            table.index(["tenant_id", "batch_id"]);
            table.index(["tenant_id", "reference_type", "reference_id"]);
            table.check("stock_reservations_quantity_check", col("quantity").ge(1));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
