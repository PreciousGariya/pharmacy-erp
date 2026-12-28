use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("suppliers", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.string("name");
            table.string("gstin").length(15).nullable();
            table.string("drug_licence").length(100).nullable();
            table.string("phone").length(30).nullable();
            table.string("email").nullable();
            table.string("address").length(500).nullable();
            table.integer("credit_days");
            table.string("status").length(20);
            table.timestamps();
            table.unique(["tenant_id", "name"]);
            
            table.unique(["tenant_id", "id"]);
        })
        .await
}
