use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ward_requests", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.foreign_id("ward_id");
            table.string("number").length(30);
            table.string("status").length(20);
            table.string("notes").length(500).nullable();
            table.string("decision_reason").length(500).nullable();
            table.foreign_id("requested_by").references("users").restrict_on_delete();
            table.foreign_id("decided_by").nullable().references("users").restrict_on_delete();
            table.timestamp("decided_at").nullable();
            table.timestamp("created_at");
            table.timestamp("updated_at");
            table.unique(["branch_id", "number"]);
            table.index(["tenant_id", "branch_id", "id"]);
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
            table.foreign(["tenant_id", "ward_id"]).references("wards", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
