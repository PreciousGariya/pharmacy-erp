use app::modules::rbac::Permission;
use app::modules::tenants::{Tenancy, TenantStatus};
use app::modules::users::{MembershipStatus, User};
use laravel::model::update;
use laravel::testing::prelude::*;

use crate::support::tenant;

const PROTECTED: [&str; 5] = ["me", "branches", "members", "roles", "audit-events"];

#[laravel::test]
async fn guests_and_people_without_a_tenant_reach_nothing(app: Application) -> laravel::Result<()> {
    let outsider = User::factory().create().await?;

    for path in PROTECTED {
        app.get(format!("/api/v1/{path}"))
            .await
            .assert_unauthorized()
            .assert_json_path("code", "unauthenticated");
        if path != "me" {
            app.get(format!("/api/v1/{path}"))
                .acting_as(&outsider)
                .await
                .assert_forbidden();
        }
    }

    app.get("/api/v1/me")
        .acting_as(&outsider)
        .await
        .assert_ok()
        .assert_json_path("context", json!(null));

    Ok(())
}

#[laravel::test]
async fn another_tenants_records_dont_exist(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;
    let birch = tenant("birch").await?;
    let role = birch.role("Cashier").await?;
    let membership = birch.admin_membership().await?;

    for (path, body) in [
        (format!("branches/{}", birch.branch.id), json!({ "name": "Taken" })),
        (format!("members/{}", membership.id), json!({ "status": "disabled" })),
        (format!("roles/{}", role.id), json!({ "name": "Taken" })),
    ] {
        app.patch(format!("/api/v1/{path}"))
            .acting_as(&asha.admin)
            .json(body)
            .await
            .assert_not_found();
    }

    // Lists hold only the caller's tenant, whatever tenant the client claims...
    let claimed = birch.tenant.id.to_string();
    for path in ["branches", "members", "roles", "audit-events"] {
        let response = app
            .get(format!("/api/v1/{path}?tenant_id={claimed}"))
            .header("x-tenant-id", &claimed)
            .acting_as(&asha.admin)
            .await;
        response.assert_ok();
        assert!(!response.json()["data"].as_array().unwrap().is_empty(), "{path}");
        assert!(!response.json().to_string().contains("birch"), "{path}");
    }
    let branches = app.get("/api/v1/branches").acting_as(&asha.admin).await;
    branches
        .assert_json_path("data.0.id", asha.branch.id)
        .assert_json_missing_path("data.1");

    // Roles and branches of another tenant can't be assigned...
    for foreign in [
        json!({ "role_id": role.id, "branch_id": null }),
        json!({ "role_id": asha.role("Cashier").await?.id, "branch_id": birch.branch.id }),
    ] {
        app.post("/api/v1/members")
            .acting_as(&asha.admin)
            .json(json!({ "name": "Mira", "email": "mira@asha.example", "roles": [foreign] }))
            .await
            .assert_unprocessable()
            .assert_json_path("code", "validation_failed");
    }
    app.assert_database_missing("users", json!({ "email": "mira@asha.example" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_role_in_one_branch_gives_nothing_in_another(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;
    let north = asha.add_branch("NORTH").await?;
    let (manager, _) = asha.member("Branch manager", Some(&north)).await?;

    let tenancy = Tenancy::load(manager.id, None, None).await?.unwrap();
    assert_eq!(tenancy.branches(), [north.id]);
    assert!(tenancy.require_in(Permission::SalesCancel, north.id).is_ok());
    assert_eq!(
        tenancy
            .require_in(Permission::SalesCancel, asha.branch.id)
            .unwrap_err()
            .status(),
        404
    );
    assert_eq!(
        tenancy
            .require_in(Permission::PrescriptionsVerify, north.id)
            .unwrap_err()
            .status(),
        403
    );
    assert_eq!(tenancy.require(Permission::SalesCancel).unwrap_err().status(), 403);

    let branches = app.get("/api/v1/branches").acting_as(&manager).await;
    branches
        .assert_json_path("data.0.id", north.id)
        .assert_json_missing_path("data.1");

    for (branch, status) in [(asha.branch.id, 404), (north.id, 204)] {
        let context = json!({ "tenant_id": asha.tenant.id, "branch_id": branch });
        assert_eq!(choose(&app, &manager, context).await, status);
    }

    // `users.manage` counts only for the whole tenant...
    let (local_admin, _) = asha.member("Tenant admin", Some(&north)).await?;
    app.get("/api/v1/members")
        .acting_as(&local_admin)
        .await
        .assert_forbidden();

    Ok(())
}

async fn choose(app: &Application, user: &User, context: serde_json::Value) -> u16 {
    let cookie = app.get("/api/v1/csrf-cookie").await;

    app.put("/api/v1/me/context")
        .with_cookies_from(&cookie)
        .acting_as(user)
        .json(context)
        .await
        .status()
        .as_u16()
}

#[laravel::test]
async fn disabling_a_member_or_suspending_a_tenant_acts_at_once(app: Application) -> laravel::Result<()> {
    let mut asha = tenant("asha").await?;
    let (cashier, mut membership) = asha.member("Cashier", Some(&asha.branch)).await?;

    app.get("/api/v1/branches").acting_as(&cashier).await.assert_ok();
    update!(membership {
        status: MembershipStatus::Disabled
    })
    .await?;
    app.get("/api/v1/branches").acting_as(&cashier).await.assert_forbidden();

    app.get("/api/v1/branches").acting_as(&asha.admin).await.assert_ok();
    app.command("tenant:status asha suspended").await.assert_successful();
    app.get("/api/v1/branches")
        .acting_as(&asha.admin)
        .await
        .assert_forbidden();

    asha.tenant.refresh().await?;
    assert_eq!(asha.tenant.status, TenantStatus::Suspended);
    app.assert_database_has("branches", json!({ "id": asha.branch.id }))
        .await;

    Ok(())
}
