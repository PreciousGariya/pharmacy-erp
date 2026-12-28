use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("purchase_invoices", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("supplier_id");
            // Numbers restart each financial year, which begins in April...
            table.string("invoice_no").length(50);
            table.integer("financial_year");
            table.date("invoiced_on");
            table.date("due_on");
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            // What the supplier's total differs from the received goods by...
            table.decimal("difference", 19, 4);
            table.decimal("total", 19, 4);
            table.string("notes").length(500).nullable();
            table.foreign_id("posted_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.unique(["supplier_id", "invoice_no", "financial_year"]);
            table.index(["tenant_id", "branch_id", "id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "supplier_id"]).references("suppliers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
