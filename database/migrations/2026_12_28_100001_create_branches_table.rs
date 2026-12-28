use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("branches", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.string("code").length(20);
            table.string("name");
            table.string("address").length(500).nullable();
            table.string("status").length(20);
            table.timestamps();

            table.unique(["tenant_id", "code"]);
            // Other tables reference a branch together with its tenant...
            table.unique(["tenant_id", "id"]);
        })
        .await
}
