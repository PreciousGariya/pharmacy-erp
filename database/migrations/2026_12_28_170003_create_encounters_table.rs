use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("encounters", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("integration_id");
            table.string("external_id").length(100);
            table.string("kind").length(10);
            table.string("patient_external_id").length(100);
            table.string("patient_name").length(255);
            table.string("ward").length(100).nullable();
            table.string("status").length(20);
            table.timestamp("opened_at");
            table.timestamp("discharged_at").nullable();
            table.timestamp("updated_at");
            table.unique(["integration_id", "external_id"]);
            table.index(["tenant_id", "branch_id", "id"]);
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "integration_id"]).references("integrations", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
