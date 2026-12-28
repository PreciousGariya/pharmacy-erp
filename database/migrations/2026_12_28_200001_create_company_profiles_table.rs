use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("company_profiles", |table| {
            table.id();
            table.foreign_id("tenant_id").unique().constrained().restrict_on_delete();
            table.string("legal_name").length(255).nullable();
            table.string("address").length(500).nullable();
            table.string("phone").length(30).nullable();
            table.string("email").length(255).nullable();
            table.string("website").length(255).nullable();
            // For branches without their own...
            table.string("gstin").length(15).nullable();
            table.string("pan").length(10).nullable();
            table.string("registration_number").length(50).nullable();
            table.string("invoice_note").length(500).nullable();
            table.foreign_id("logo_id").nullable();
            table.timestamps();
            table
                .foreign(["tenant_id", "logo_id"])
                .references("company_logos", ["tenant_id", "id"])
                .restrict_on_delete();
        })
        .await
}
