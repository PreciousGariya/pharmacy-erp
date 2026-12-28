use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("compliance_signoffs", |table| {
            table.id();
            table.foreign_id("tenant_id").constrained().restrict_on_delete();
            table.foreign_id("branch_id");
            table.string("area").length(30);
            // The official text the interpretation is based on, with its version...
            table.string("reference").length(500);
            table.string("jurisdiction").length(100);
            table.string("interpretation").length(2000);
            table.date("effective_from");
            table.date("review_on");
            // What entitles the signer, such as a pharmacist's registration...
            table.string("credential").length(255);
            table.foreign_id("signed_by").references("users").restrict_on_delete();
            table.timestamp("created_at");
            table.foreign_id("withdrawn_by").nullable().references("users").restrict_on_delete();
            table.timestamp("withdrawn_at").nullable();
            table.string("withdrawn_reason").length(500).nullable();
            table.index(["tenant_id", "branch_id"]);
            
            table.unique(["tenant_id", "id"]);
            table.foreign(["tenant_id", "branch_id"]).references("branches", ["tenant_id", "id"]).restrict_on_delete();
        })
        .await
}
