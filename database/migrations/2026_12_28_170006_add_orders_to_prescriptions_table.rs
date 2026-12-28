use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("prescriptions", |table| {
            table.foreign_id("encounter_id").nullable();
            // The hospital's number of the order...
            table.string("external_id").length(100).nullable();
            // An order from a hospital has no author here...
            table.foreign_id("created_by").nullable().change();
            table.unique(["encounter_id", "external_id"]);
            table.foreign(["tenant_id", "encounter_id"]).references("encounters", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
