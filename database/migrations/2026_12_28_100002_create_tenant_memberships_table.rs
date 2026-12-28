use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenant_memberships", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("user_id").constrained().restrict_on_delete();
            table.string("name");
            table.string("status").length(20);
            table.timestamps();

            table.unique(["tenant_id", "user_id"]);
            table.unique(["tenant_id", "id"]);
        })
        .await
}
