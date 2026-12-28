use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("journal_lines", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("journal_entry_id");
            table.foreign_id("customer_id").nullable();
            table.foreign_id("supplier_id").nullable();
            table.string("account").length(30);
            table.decimal("debit", 19, 4);
            table.decimal("credit", 19, 4);
            table.index(["tenant_id", "account"]);
            table.check("journal_lines_debit_check", col("debit").ge(0));
            table.check("journal_lines_credit_check", col("credit").ge(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "journal_entry_id"]).references("journal_entries", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "customer_id"]).references("customers", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "supplier_id"]).references("suppliers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
