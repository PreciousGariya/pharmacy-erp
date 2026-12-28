use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenant_memberships", |table| {
            // Support access ends by itself...
            table.timestamp("expires_at").nullable();
        })
        .await
}
