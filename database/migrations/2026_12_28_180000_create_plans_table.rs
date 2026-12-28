use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("plans", |table| {
            table.id();
            table.string("name").length(100).unique();
            // Without a number there is no limit...
            table.integer("max_branches").nullable();
            table.integer("max_members").nullable();
            table.json("features");
            table.timestamps();
        })
        .await
}
