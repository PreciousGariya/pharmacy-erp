use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("stock_movements", |table| {
            // For the reorder forecast, which reads the last months of a branch...
            table.index(["tenant_id", "branch_id", "created_at"]);
        })
        .await
}
