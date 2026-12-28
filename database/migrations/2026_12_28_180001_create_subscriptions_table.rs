use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("subscriptions", |table| {
            table.id();
            table.foreign_id("tenant_id").unique().constrained().restrict_on_delete();
            table.foreign_id("plan_id").constrained().restrict_on_delete();
            // The last day. Without one the plan has no end...
            table.date("ends_on").nullable();
            table.timestamps();
        })
        .await?;

    // Pharmacies that are here already keep all they can do...
    let now = laravel::now();
    db::query!(
        "INSERT INTO plans (name, max_branches, max_members, features, created_at, updated_at)
         VALUES ('Complete', NULL, NULL, JSON_ARRAY('hospital', 'wholesale', 'online_orders'), {now}, {now})"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO subscriptions (tenant_id, plan_id, created_at, updated_at)
         SELECT t.id, p.id, {now}, {now} FROM tenants t JOIN plans p ON p.name = 'Complete'"
    )
    .statement()
    .await?;

    Ok(())
}
