use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("customers", |table| {
            table.string("kind").length(20).default("retail");
            table.string("drug_licence").length(100).nullable();
            table.date("licence_valid_until").nullable();
            table.integer("credit_days").default(0);
        })
        .await
}
