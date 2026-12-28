use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("medicine_batches", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("medicine_id");
            table.string("batch_no").length(50);
            table.date("manufactured_on").nullable();
            // As printed on the pack, and the last day it may be sold...
            table.string("expiry_printed").length(20);
            table.date("expires_on");
            // Both prices are for `price_quantity` base units...
            table.decimal("mrp", 19, 4);
            table.decimal("price", 19, 4);
            table.big_integer("price_quantity");
            table.string("status").length(20);
            table.timestamps();
            table.unique(["medicine_id", "batch_no"]);
            table.index(["tenant_id", "expires_on"]);
            table.check("medicine_batches_price_check", col("price").ge(0));
            table.check("medicine_batches_mrp_check", col("price").le(col("mrp")));
            table.check("medicine_batches_price_quantity_check", col("price_quantity").ge(1));
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "medicine_id"]).references("medicines", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
