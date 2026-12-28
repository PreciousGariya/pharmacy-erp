use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stock_balances", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("location_id");
            table.foreign(["tenant_id", "branch_id", "location_id"]).references("locations", ["tenant_id", "branch_id", "id"]).restrict_on_delete();
            table.foreign_id("batch_id");
            table.string("bucket").length(20);
            table.big_integer("quantity");
            table.unique(["location_id", "batch_id", "bucket"]);
            table.index(["tenant_id", "branch_id"]);
            table.check("stock_balances_quantity_check", col("quantity").ge(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
