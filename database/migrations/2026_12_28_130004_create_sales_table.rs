use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sales", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("prescription_id").nullable();
            table.string("number").length(16);
            // The day where the branch is, for reports and tax periods...
            table.date("sold_on");
            table.string("customer_name").nullable();
            table.string("customer_phone").length(30).nullable();
            // Name, address, GSTIN and licence of the branch as they were on the day...
            table.json("seller");
            table.decimal("discount", 19, 4);
            table.decimal("taxable", 19, 4);
            table.decimal("tax", 19, 4);
            table.decimal("total", 19, 4);
            table.foreign_id("sold_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.unique(["tenant_id", "number"]);
            table.index(["tenant_id", "branch_id", "id"]);
            table.index(["tenant_id", "branch_id", "sold_on"]);
            table.check("sales_total_check", col("total").ge(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "prescription_id"]).references("prescriptions", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
