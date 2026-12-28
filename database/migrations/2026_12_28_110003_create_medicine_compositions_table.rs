use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("medicine_compositions", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("medicine_id");
            table.foreign_id("salt_id");
            table.string("strength").length(50);
            table.unique(["medicine_id", "salt_id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "salt_id"]).references("salts", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
