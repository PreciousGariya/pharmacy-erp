use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("payment_allocations", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("payment_id");
            // The document the money is for...
            table.foreign_id("sale_id").nullable();
            table.foreign_id("sale_return_id").nullable();
            table.foreign_id("purchase_invoice_id").nullable();
            table.decimal("amount", 19, 4);
            table.timestamp("created_at");
            table.check("payment_allocations_amount_check", col("amount").gt(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "payment_id"]).references("payments", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "sale_id"]).references("sales", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "sale_return_id"]).references("sale_returns", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "purchase_invoice_id"]).references("purchase_invoices", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
