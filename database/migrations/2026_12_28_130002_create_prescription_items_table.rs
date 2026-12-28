use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("prescription_items", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("prescription_id");
            table.foreign_id("medicine_id");
            // Both in base units...
            table.big_integer("quantity");
            table.big_integer("dispensed");
            table.string("dosage").length(255).nullable();
            table.unique(["prescription_id", "medicine_id"]);
            table.check("prescription_items_quantity_check", col("quantity").ge(1));
            table.check("prescription_items_dispensed_check", col("dispensed").ge(0));
            table.check("prescription_items_limit_check", col("dispensed").le(col("quantity")));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "prescription_id"]).references("prescriptions", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
