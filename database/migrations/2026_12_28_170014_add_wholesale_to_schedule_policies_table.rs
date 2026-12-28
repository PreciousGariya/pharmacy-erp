use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("schedule_policies", |table| {
            table.boolean("wholesale").default(false);
        })
        .await
}
