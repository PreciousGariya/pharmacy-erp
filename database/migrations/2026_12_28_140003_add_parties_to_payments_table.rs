use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("payments", |table| {
            table.foreign_id("customer_id").nullable();
            table.foreign(["tenant_id", "customer_id"]).references("customers", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign_id("supplier_id").nullable();
            table.foreign(["tenant_id", "supplier_id"]).references("suppliers", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign_id("cash_shift_id").nullable();
            table.foreign(["tenant_id", "cash_shift_id"]).references("cash_shifts", ["tenant_id", "id"]).restrict_on_delete();
            // The sale an online payment was asked for. It is allocated when the money arrives...
            table.foreign_id("requested_sale_id").nullable();
            table.foreign(["tenant_id", "requested_sale_id"]).references("sales", ["tenant_id", "id"]).restrict_on_delete();
            table.string("provider").length(30).nullable();
            table.string("provider_reference").length(100).nullable();
            table.unique(["provider", "provider_reference"]);
        })
        .await
}
