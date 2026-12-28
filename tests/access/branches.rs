use laravel::testing::prelude::*;

use crate::support::tenant;

#[laravel::test]
async fn an_admin_manages_branches_and_each_change_is_audited(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;

    let created = app
        .post("/api/v1/branches")
        .acting_as(&asha.admin)
        .json(json!({ "code": "north", "name": "North", "tenant_id": 999 }))
        .await;
    created.assert_created().assert_json_path("data.code", "NORTH");
    let id = created.json()["data"]["id"].as_i64().unwrap();
    app.assert_database_has("branches", json!({ "id": id, "tenant_id": asha.tenant.id }))
        .await;

    app.post("/api/v1/branches")
        .acting_as(&asha.admin)
        .json(json!({ "code": "NORTH", "name": "Again" }))
        .await
        .assert_unprocessable()
        .assert_json_path("field_errors.code.0", "A branch with this code already exists.");

    app.patch(format!("/api/v1/branches/{id}"))
        .acting_as(&asha.admin)
        .header("x-request-id", "test-request-1")
        .json(json!({ "status": "inactive" }))
        .await
        .assert_ok()
        .assert_json_path("data.name", "North");

    app.assert_database_has(
        "audit_events",
        json!({
            "action": "branch.updated", "tenant_id": asha.tenant.id, "actor_user_id": asha.admin.id,
            "target_id": id, "request_id": "test-request-1",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn members_without_the_permission_cant_manage_branches(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;
    let (cashier, _) = asha.member("Cashier", None).await?;

    app.post("/api/v1/branches")
        .acting_as(&cashier)
        .json(json!({ "code": "X", "name": "X" }))
        .await
        .assert_forbidden();
    app.patch(format!("/api/v1/branches/{}", asha.branch.id))
        .acting_as(&cashier)
        .json(json!({ "name": "X" }))
        .await
        .assert_forbidden();

    Ok(())
}
