use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("locations", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.string("code").length(20);
            table.string("name");
            table.string("storage").length(20);
            table.string("status").length(20);
            table.timestamps();
            table.unique(["branch_id", "code"]);
            // Stock references a location together with its branch...
            table.unique(["tenant_id", "branch_id", "id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await?;

    // Every branch has a place for its stock. New branches get theirs in `branches::create`...
    db::query!(
        "INSERT INTO locations (tenant_id, branch_id, code, name, storage, status, created_at, updated_at)
         SELECT tenant_id, id, 'STORE', 'Store', 'ambient', 'active', created_at, created_at FROM branches"
    )
    .statement()
    .await?;

    Ok(())
}
