use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("integration_medicines", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("integration_id");
            table.string("code").length(100);
            table.foreign_id("medicine_id");
            table.foreign_id("mapped_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.unique(["integration_id", "code"]);
            table.foreign(["tenant_id", "integration_id"]).references("integrations", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
