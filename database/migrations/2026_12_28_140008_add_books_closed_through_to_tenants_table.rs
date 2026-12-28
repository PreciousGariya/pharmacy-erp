use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tenants", |table| {
            // Nothing may be posted on or before this day...
            table.date("books_closed_through").nullable();
        })
        .await
}
