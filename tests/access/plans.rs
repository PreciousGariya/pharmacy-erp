use app::modules::users::User;
use laravel::auth::{ResetPasswordEmail, TwoFactorCredentials};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::{db, mail};

use crate::support::tenant;

async fn operator(app: &Application) -> laravel::Result<User> {
    app.command("platform:admin operator@service.example")
        .await
        .assert_successful();
    let mut user = User::query()
        .filter(User::email.eq("operator@service.example"))
        .first_or_fail()
        .await?;
    app.get("/api/v1/platform/tenants")
        .acting_as(&user)
        .await
        .assert_forbidden();
    update!(user {
        two_factor: &TwoFactorCredentials::generate()?
    })
    .await?;

    Ok(user)
}

#[laravel::test]
async fn a_tenant_is_provisioned_suspended_and_back_with_its_data(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let asha = tenant("asha").await?;
    let operator = operator(&app).await?;
    let small = json!({ "name": "Small", "max_branches": 1, "max_members": 2, "features": [] });
    app.post("/api/v1/platform/plans")
        .acting_as(&asha.admin)
        .json(&small)
        .await
        .assert_forbidden();
    let plan = app
        .post("/api/v1/platform/plans")
        .acting_as(&operator)
        .json(&small)
        .await;
    plan.assert_created();
    let plan_id = plan.json()["data"]["id"].as_i64().unwrap();

    let new = |slug: &str| {
        json!({
            "name": "Dawn", "slug": slug, "mode": "retail", "timezone": "Asia/Kolkata", "branch_code": "main",
            "branch_name": "Main", "admin_name": "Dawn Admin", "admin_email": "admin@dawn.example", "plan_id": plan_id,
        })
    };
    let create = async |body| {
        app.post("/api/v1/platform/tenants")
            .acting_as(&operator)
            .json(body)
            .await
    };
    create(new("asha")).await.assert_unprocessable();
    let made = create(new("dawn")).await;
    made.assert_created();
    let id = made.json()["data"]["id"].as_i64().unwrap();
    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);
    let admin = User::query()
        .filter(User::email.eq("admin@dawn.example"))
        .first_or_fail()
        .await?;
    app.get("/api/v1/me")
        .acting_as(&admin)
        .await
        .assert_json_path("context.tenant.name", "Dawn");

    // Running the service opens no pharmacy...
    app.get("/api/v1/me")
        .acting_as(&operator)
        .await
        .assert_json_path("context", json!(null));
    for path in ["branches", "medicines", "sales", "prescriptions", "audit-events"] {
        app.get(format!("/api/v1/{path}"))
            .acting_as(&operator)
            .await
            .assert_forbidden();
    }

    let set = async |status: &str| {
        app.put(format!("/api/v1/platform/tenants/{id}"))
            .acting_as(&operator)
            .json(json!({ "status": status, "plan_id": plan_id, "ends_on": null }))
            .await
            .assert_no_content();
    };
    set("suspended").await;
    app.get("/api/v1/branches").acting_as(&admin).await.assert_forbidden();
    app.assert_database_has("branches", json!({ "tenant_id": id })).await;
    set("active").await;
    app.get("/api/v1/branches").acting_as(&admin).await.assert_ok();
    // The tenant sees in its own trail what the service did...
    let trail = app.get("/api/v1/audit-events").acting_as(&admin).await;
    assert!(trail.text().contains("tenant.standing_changed"));

    app.command("platform:admin operator@service.example --revoke")
        .await
        .assert_successful();
    app.get("/api/v1/platform/tenants")
        .acting_as(&User::find_or_fail(operator.id).await?)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn a_plan_limits_what_is_added_and_takes_nothing_away(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;
    let operator = operator(&app).await?;
    let (cashier, _) = asha.member("Cashier", Some(&asha.branch)).await?;
    let plan = |branches: i64, members: i64| json!({ "name": "Small", "max_branches": branches, "max_members": members, "features": [] });
    let made = app
        .post("/api/v1/platform/plans")
        .acting_as(&operator)
        .json(plan(2, 3))
        .await;
    let plan_id = made.json()["data"]["id"].as_i64().unwrap();
    let assign = async |ends_on: Option<&str>| {
        app.put(format!("/api/v1/platform/tenants/{}", asha.tenant.id))
            .acting_as(&operator)
            .json(json!({ "status": "active", "plan_id": plan_id, "ends_on": ends_on }))
            .await
            .assert_no_content();
    };
    assign(None).await;

    let branch = async |code: &str| {
        app.post("/api/v1/branches")
            .acting_as(&asha.admin)
            .json(json!({ "code": code, "name": code, "address": null }))
            .await
    };
    let second = branch("TWO").await;
    second.assert_created();
    branch("THREE").await.assert_conflict();
    let path = format!("/api/v1/branches/{}", second.json()["data"]["id"]);
    let edit = async |status: &str| {
        app.patch(&path)
            .acting_as(&asha.admin)
            .json(json!({ "status": status }))
            .await
    };
    edit("inactive").await.assert_ok();
    branch("THREE").await.assert_created();
    edit("active").await.assert_conflict();

    let role = asha.role("Cashier").await?.id;
    let member = async |email: &str, until: Option<&str>| {
        app.post("/api/v1/members")
            .acting_as(&asha.admin)
            .json(json!({
                "name": "Someone", "email": email, "access_until": until,
                "roles": [{ "role_id": role, "branch_id": asha.branch.id }],
            }))
            .await
    };
    member("one@asha.example", None).await.assert_created();
    member("two@asha.example", None).await.assert_conflict();
    app.assert_database_missing("users", json!({ "email": "two@asha.example" }))
        .await;

    // Support comes in when the tenant says so, takes no seat, and is out again by itself...
    app.travel_to("2027-01-05T06:00:00Z".parse::<laravel::time::Timestamp>()?);
    member("support@service.example", Some("2027-01-06"))
        .await
        .assert_created();
    let support = User::query()
        .filter(User::email.eq("support@service.example"))
        .first_or_fail()
        .await?;
    app.get("/api/v1/medicines").acting_as(&support).await.assert_ok();
    app.travel_to("2027-01-06T18:29:00Z".parse::<laravel::time::Timestamp>()?);
    app.get("/api/v1/medicines").acting_as(&support).await.assert_ok();
    app.travel_to("2027-01-06T18:31:00Z".parse::<laravel::time::Timestamp>()?);
    app.get("/api/v1/medicines")
        .acting_as(&support)
        .await
        .assert_forbidden();

    // A plan that ended adds nothing, but the pharmacy goes on working...
    assign(Some("2027-01-05")).await;
    member("three@asha.example", Some("2027-02-01")).await.assert_conflict();
    app.post("/api/v1/integrations")
        .acting_as(&asha.admin)
        .json(json!({ "name": "City Hospital" }))
        .await
        .assert_conflict();
    app.get("/api/v1/medicines").acting_as(&cashier).await.assert_ok();
    let active = db::query!("SELECT COUNT(*) FROM branches WHERE tenant_id = {asha.tenant.id} AND status = 'active'")
        .scalar::<i64>()
        .await?;
    assert_eq!(active, Some(2));

    Ok(())
}
