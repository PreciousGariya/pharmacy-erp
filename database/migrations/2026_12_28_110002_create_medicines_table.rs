use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("medicines", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.string("sku").length(50);
            table.string("name");
            table.string("generic_name").nullable();
            table.string("form").length(50);
            table.foreign_id("manufacturer_id").nullable();
            // `unclassified` blocks dispensing until someone classifies the medicine...
            table.string("classification").length(30);
            table.boolean("prescription_required");
            table.string("hsn_code").length(8).nullable();
            // Copied onto each posted line, so a new rate never changes an old document...
            table.decimal("gst_rate", 5, 2).nullable();
            table.boolean("cold_chain");
            table.big_integer("reorder_level").nullable();
            table.string("status").length(20);
            table.timestamps();
            table.unique(["tenant_id", "sku"]);
            table.index(["tenant_id", "name"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "manufacturer_id"]).references("manufacturers", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
