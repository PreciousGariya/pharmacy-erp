use laravel::db::Transaction;

/// The last number of each outbox. Apart from `integrations`, so that counting never waits for a
/// message that refers to the connection.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("integration_outbox_heads", |table| {
            table.big_integer("integration_id").primary();
            table.big_integer("last_sequence");
        })
        .await
}
