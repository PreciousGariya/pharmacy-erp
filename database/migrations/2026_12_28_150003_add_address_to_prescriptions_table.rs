use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("prescriptions", |table| {
            table.string("patient_address").length(500).nullable();
        })
        .await
}
