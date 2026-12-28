use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenants", |table| {
            table.id();
            table.string("name");
            table.string("slug").length(63).unique();
            table.string("status").length(20);
            table.string("mode").length(20);
            table.string("timezone").length(64);
            table.timestamps();
        })
        .await
}
