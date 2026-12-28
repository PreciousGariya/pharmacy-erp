use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("journal_entries", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.date("entry_date");
            table.string("reference_type").length(30);
            // NULL for an entry someone made by hand...
            table.big_integer("reference_id").nullable();
            table.string("narration").length(500);
            // NULL for what a payment provider reported...
            table.foreign_id("posted_by").nullable().references("users").restrict_on_delete();
            table.timestamp("created_at");
            // A document reaches the books once...
            table.unique(["tenant_id", "reference_type", "reference_id"]);
            table.index(["tenant_id", "branch_id", "entry_date"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
