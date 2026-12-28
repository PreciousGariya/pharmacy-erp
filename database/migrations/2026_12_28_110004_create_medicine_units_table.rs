use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("medicine_units", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("medicine_id");
            table.string("name").length(50);
            // How many base units it holds. The base unit's own row has 1...
            table.big_integer("quantity");
            table.string("barcode").length(64).nullable();
            table.boolean("saleable");
            table.unique(["medicine_id", "name"]);
            table.unique(["tenant_id", "barcode"]);
            table.check("medicine_units_quantity_check", col("quantity").ge(1));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
