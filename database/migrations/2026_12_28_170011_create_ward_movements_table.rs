use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ward_movements", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("ward_request_id");
            // Set for goods that came back: what they were issued as...
            table.foreign_id("issue_id").nullable().references("ward_movements").restrict_on_delete();
            table.foreign_id("batch_id");
            table.foreign_id("location_id");
            table.big_integer("quantity");
            table.big_integer("returned").default(0);
            table.decimal("cost", 19, 4);
            table.string("reason").length(500).nullable();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.index(["tenant_id", "created_at"]);
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "ward_request_id"]).references("ward_requests", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "batch_id"]).references("medicine_batches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "location_id"]).references("locations", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
