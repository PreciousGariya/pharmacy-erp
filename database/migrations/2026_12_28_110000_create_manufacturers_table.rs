use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("manufacturers", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.string("name");
            table.unique(["tenant_id", "name"]);
            
            table.unique(["tenant_id", "id"]);
        })
        .await
}
