use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cost_layers", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("batch_id");
            table.big_integer("quantity");
            table.big_integer("remaining");
            // For one base unit...
            table.decimal("unit_cost", 19, 6);
            table.string("reference_type").length(30);
            table.big_integer("reference_id");
            table.timestamp("created_at");
            table.check("cost_layers_unit_cost_check", col("unit_cost").ge(0));
            table.check("cost_layers_remaining_check", col("remaining").ge(0));
            table.check("cost_layers_quantity_check", col("remaining").le(col("quantity")));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
