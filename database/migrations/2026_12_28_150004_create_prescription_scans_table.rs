use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("prescription_scans", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("prescription_id");
            table.string("path").length(255);
            table.string("content_type").length(100);
            table.big_integer("size");
            table.string("sha256").length(64);
            table.foreign_id("uploaded_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "prescription_id"]).references("prescriptions", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
