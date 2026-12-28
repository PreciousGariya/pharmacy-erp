use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("goods_receipts", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("location_id");
            table.foreign(["tenant_id", "branch_id", "location_id"]).references("locations", ["tenant_id", "branch_id", "id"]).restrict_on_delete();
            table.foreign_id("supplier_id");
            table.foreign_id("purchase_order_id").nullable();
            table.foreign_id("purchase_invoice_id").nullable();
            table.string("number").length(50);
            table.string("status").length(20);
            table.string("delivery_note").length(100).nullable();
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.foreign_id("posted_by").nullable().references("users").restrict_on_delete();
            table.timestamp("posted_at").nullable();
            table.timestamps();
            table.unique(["branch_id", "number"]);
            table.index(["tenant_id", "branch_id", "id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "supplier_id"]).references("suppliers", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "purchase_order_id"]).references("purchase_orders", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "purchase_invoice_id"]).references("purchase_invoices", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
