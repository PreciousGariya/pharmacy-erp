use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("stock_adjustments", |table| {
            // How, before whom and with which certificate goods were destroyed...
            table.string("method").length(255).nullable();
            table.string("witness").length(255).nullable();
            table.string("certificate").length(100).nullable();
        })
        .await
}
