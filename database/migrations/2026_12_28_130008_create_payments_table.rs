use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("payments", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            // `in` from a customer, `out` to one or to a supplier...
            table.string("direction").length(5);
            table.string("mode").length(20);
            table.string("status").length(20);
            table.decimal("amount", 19, 4);
            // Cash handed over, to print the change...
            table.decimal("tendered", 19, 4).nullable();
            // The number the card terminal or UPI app showed...
            table.string("reference").length(100).nullable();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamps();
            table.index(["tenant_id", "branch_id", "id"]);
            table.check("payments_amount_check", col("amount").gt(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
