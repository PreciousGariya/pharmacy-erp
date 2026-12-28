use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ward_request_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("ward_request_id");
            table.foreign_id("medicine_id");
            table.big_integer("quantity");
            table.unique(["ward_request_id", "medicine_id"]);
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "ward_request_id"]).references("ward_requests", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
