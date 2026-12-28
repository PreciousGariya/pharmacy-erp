use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cash_movements", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("cash_shift_id");
            table.string("kind").length(20);
            table.decimal("amount", 19, 4);
            table.string("reason").length(500);
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.check("cash_movements_amount_check", col("amount").gt(0));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "cash_shift_id"]).references("cash_shifts", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
