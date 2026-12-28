use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("integrations", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.string("name").length(255);
            table.string("key_id").length(40).unique();
            // Encrypted with APP_KEY...
            table.text("secret");
            // The account that takes what the hospital pays for...
            table.foreign_id("customer_id");
            table.string("status").length(20);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.timestamp("updated_at");
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "customer_id"]).references("customers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
