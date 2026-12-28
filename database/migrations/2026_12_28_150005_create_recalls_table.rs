use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("recalls", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("batch_id");
            // The batch until the recall is withdrawn, then NULL: the unique key allows one recall each...
            table.big_integer("in_force_for").nullable().unique();
            table.string("status").length(20);
            table.string("notice").length(255).nullable();
            table.string("reason").length(500);
            table.foreign_id("opened_by").references("users").restrict_on_delete();
            table.foreign_id("closed_by").nullable().references("users").restrict_on_delete();
            table.string("outcome").length(500).nullable();
            table.timestamp("created_at");
            table.timestamp("closed_at").nullable();
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
