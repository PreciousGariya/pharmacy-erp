use laravel::testing::prelude::*;

use crate::support::tenant;

#[laravel::test]
async fn an_admin_creates_and_edits_roles(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;

    let created = app
        .post("/api/v1/roles")
        .acting_as(&asha.admin)
        .json(json!({ "name": "Stock auditor", "permissions": ["inventory.view", "inventory.view"] }))
        .await;
    created.assert_created();
    let id = created.json()["data"]["id"].as_i64().unwrap();
    app.assert_database_has(
        "role_permissions",
        json!({ "role_id": id, "permission": "inventory.view" }),
    )
    .await;

    app.patch(format!("/api/v1/roles/{id}"))
        .acting_as(&asha.admin)
        .json(json!({ "permissions": ["audit.view"] }))
        .await
        .assert_no_content();
    app.assert_database_missing(
        "role_permissions",
        json!({ "role_id": id, "permission": "inventory.view" }),
    )
    .await;

    app.post("/api/v1/roles")
        .acting_as(&asha.admin)
        .json(json!({ "name": "Made up", "permissions": ["everything"] }))
        .await
        .assert_unprocessable();
    app.post("/api/v1/roles")
        .acting_as(&asha.admin)
        .json(json!({ "name": "Cashier", "permissions": [] }))
        .await
        .assert_unprocessable()
        .assert_json_path("field_errors.name.0", "A role with this name already exists.");

    Ok(())
}

#[laravel::test]
async fn the_admin_role_is_locked_and_others_cant_edit_roles(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;
    let admin_role = asha.role("Tenant admin").await?;
    let (manager, _) = asha.member("Branch manager", None).await?;

    app.patch(format!("/api/v1/roles/{}", admin_role.id))
        .acting_as(&asha.admin)
        .json(json!({ "permissions": [] }))
        .await
        .assert_conflict();
    app.patch(format!("/api/v1/roles/{}", asha.role("Branch manager").await?.id))
        .acting_as(&manager)
        .json(json!({ "permissions": ["users.manage"] }))
        .await
        .assert_forbidden();

    Ok(())
}
