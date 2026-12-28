use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assistant_settings", |table| {
            table.id();
            table.foreign_id("tenant_id").unique().constrained().restrict_on_delete();
            // Each sends another kind of data to the provider, so each is its own decision...
            table.boolean("invoices").default(false);
            table.boolean("prescriptions").default(false);
            table.boolean("questions").default(false);
            table.timestamps();
        })
        .await
}
