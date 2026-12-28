use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("user_roles", |table| {
            table.id();
            table.foreign_id("tenant_id");
            table.foreign_id("membership_id");
            table.foreign_id("role_id");
            // NULL grants the role in every branch of the tenant...
            table.foreign_id("branch_id").nullable();

            table
                .foreign(["tenant_id", "membership_id"])
                .references("tenant_memberships", ["tenant_id", "id"])
                .restrict_on_delete();
            table
                .foreign(["tenant_id", "role_id"])
                .references("roles", ["tenant_id", "id"])
                .restrict_on_delete();
            table
                .foreign(["tenant_id", "branch_id"])
                .references("branches", ["tenant_id", "id"])
                .restrict_on_delete();
        })
        .await
}
