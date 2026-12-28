use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("sales", |table| {
            table.foreign_id("customer_id").nullable();
            table.foreign(["tenant_id", "customer_id"]).references("customers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
