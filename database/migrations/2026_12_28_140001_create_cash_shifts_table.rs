use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cash_shifts", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("user_id").references("users").restrict_on_delete();
            // The user while the shift is open, then NULL: the unique key allows one open shift each...
            table.big_integer("open_for").nullable();
            table.string("status").length(20);
            table.decimal("opening_cash", 19, 4);
            table.decimal("expected_cash", 19, 4).nullable();
            table.decimal("counted_cash", 19, 4).nullable();
            table.string("notes").length(500).nullable();
            table.foreign_id("approved_by").nullable().references("users").restrict_on_delete();
            table.timestamp("opened_at");
            table.timestamp("closed_at").nullable();
            table.timestamp("approved_at").nullable();
            table.unique(["branch_id", "open_for"]);
            table.index(["tenant_id", "branch_id", "id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
