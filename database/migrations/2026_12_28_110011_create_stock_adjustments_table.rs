use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stock_adjustments", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("location_id");
            table.foreign(["tenant_id", "branch_id", "location_id"]).references("locations", ["tenant_id", "branch_id", "id"]).restrict_on_delete();
            table.string("kind").length(20);
            table.string("status").length(20);
            table.string("reason").length(500);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.foreign_id("decided_by").nullable().references("users").restrict_on_delete();
            table.timestamp("decided_at").nullable();
            table.timestamps();
            table.index(["tenant_id", "branch_id", "id"]);
            
            table.unique(["tenant_id", "id"]);
        })
        .await
}
