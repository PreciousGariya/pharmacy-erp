use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("sales", |table| {
            table.foreign_id("encounter_id").nullable();
            // The buyer's details as they were...
            table.json("buyer").nullable();
            table.date("due_on").nullable();
            table.foreign(["tenant_id", "encounter_id"]).references("encounters", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
