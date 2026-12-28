use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stock_adjustment_lines", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("adjustment_id");
            table.foreign_id("batch_id");
            table.string("bucket").length(20);
            table.big_integer("expected").nullable();
            table.big_integer("counted").nullable();
            table.big_integer("quantity");
            table.decimal("unit_cost", 19, 6).nullable();
            table.unique(["adjustment_id", "batch_id", "bucket"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "adjustment_id"]).references("stock_adjustments", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
