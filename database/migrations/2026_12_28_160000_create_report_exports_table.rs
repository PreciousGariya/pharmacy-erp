use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("report_exports", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("user_id").constrained().restrict_on_delete();
            table.string("report").length(50);
            table.string("format").length(10);
            table.string("status").length(20);
            table.json("branch_ids");
            table.date("date_from");
            table.date("date_to");
            table.integer("row_count").nullable();
            // Whether the file shows what goods cost...
            table.boolean("with_cost").default(false);
            table.string("problem").length(255).nullable();
            table.timestamp("created_at");
            table.timestamp("finished_at").nullable();
            table.timestamp("expires_at");

            table.index(["tenant_id", "user_id", "id"]);
            table.index("expires_at");
        })
        .await
}
