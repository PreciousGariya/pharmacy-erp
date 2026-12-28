use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("roles", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.string("name").length(100);
            table.boolean("locked").default(false);
            table.timestamps();

            table.unique(["tenant_id", "name"]);
            table.unique(["tenant_id", "id"]);
        })
        .await
}
