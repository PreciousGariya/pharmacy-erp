use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("company_logos", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.string("path").length(255);
            table.string("content_type").length(100);
            table.string("sha256").length(64);
            table.foreign_id("uploaded_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            // Earlier logos stay, because the invoices printed with them do...
            table.unique(["tenant_id", "sha256"]);
            table.unique(["tenant_id", "id"]);
        })
        .await
}
