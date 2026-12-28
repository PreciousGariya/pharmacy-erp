use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("branches", |table| {
            table.string("phone").length(30).nullable();
            table.string("gstin").length(15).nullable();
            table.string("drug_licence").length(100).nullable();
            // Begins the branch's invoice numbers. A branch without one can't sell...
            table.string("invoice_prefix").length(4).nullable();
            // The largest discount that needs no `sales.discount.override`...
            table.decimal("discount_limit", 5, 2).default(0);
            table.unique(["tenant_id", "invoice_prefix"]);
        })
        .await?;

    // Codes are unique in a tenant, so prefixes taken from them are too...
    db::query!("UPDATE branches SET invoice_prefix = code WHERE code REGEXP '^[A-Z0-9]{{1,4}}$'")
        .update()
        .await?;

    Ok(())
}
