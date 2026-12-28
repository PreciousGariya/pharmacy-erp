use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stock_movements", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("location_id");
            table.foreign(["tenant_id", "branch_id", "location_id"]).references("locations", ["tenant_id", "branch_id", "id"]).restrict_on_delete();
            table.foreign_id("batch_id");
            table.string("bucket").length(20);
            table.big_integer("quantity");
            table.string("kind").length(30);
            // NULL when stock only changes place, which leaves its cost alone...
            table.foreign_id("cost_layer_id").nullable();
            table.string("reference_type").length(30);
            table.big_integer("reference_id").nullable();
            table.big_integer("reference_line");
            table.foreign_id("reversal_of").nullable().references("stock_movements").restrict_on_delete();
            table.foreign_id("actor_user_id").references("users").restrict_on_delete();
            table.string("reason").length(500).nullable();
            table.timestamp("created_at");
            table.index(["tenant_id", "batch_id", "id"]);
            // Posting the same document line twice fails here, whatever the code above it does...
            table.unique(["tenant_id", "reference_type", "reference_id", "reference_line", "kind", "location_id", "bucket", "cost_layer_id"]).name("stock_movements_once");
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "cost_layer_id"]).references("cost_layers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
