use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("role_permissions", |table| {
            table.id();
            table.foreign_id("tenant_id");
            table.foreign_id("role_id");
            table.string("permission").length(100);

            table.unique(["role_id", "permission"]);
            table
                .foreign(["tenant_id", "role_id"])
                .references("roles", ["tenant_id", "id"])
                .restrict_on_delete();
        })
        .await
}
