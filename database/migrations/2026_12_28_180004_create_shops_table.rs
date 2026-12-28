use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("shops", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id").unique();
            // Its public address, unique over all tenants...
            table.string("slug").length(63).unique();
            table.boolean("open").default(false);
            table.integer("hold_hours");
            table.string("notice").length(500).nullable();
            table.timestamps();
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
