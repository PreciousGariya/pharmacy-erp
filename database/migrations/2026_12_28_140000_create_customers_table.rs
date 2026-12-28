use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("customers", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.string("name");
            table.string("phone").length(30).nullable();
            table.string("email").nullable();
            table.string("gstin").length(15).nullable();
            table.string("address").length(500).nullable();
            // What the customer may owe at most. Zero means no credit...
            table.decimal("credit_limit", 19, 4);
            table.string("status").length(20);
            table.timestamps();
            table.index(["tenant_id", "name"]);
            table.index(["tenant_id", "phone"]);
            table.check("customers_credit_limit_check", col("credit_limit").ge(0));
            
            table.unique(["tenant_id", "id"]);
        })
        .await
}
