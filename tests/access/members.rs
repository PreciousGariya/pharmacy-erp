use app::modules::users::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::testing::prelude::*;

use crate::support::tenant;

#[laravel::test]
async fn adding_a_member_doesnt_reveal_an_existing_account(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let asha = tenant("asha").await?;
    let birch = tenant("birch").await?;
    let role = asha.role("Cashier").await?;
    let mut answers = Vec::new();

    for email in ["new@asha.example", birch.admin.email.as_str()] {
        let response = app
            .post("/api/v1/members")
            .acting_as(&asha.admin)
            .json(json!({
                "name": "Mira", "email": email,
                "roles": [{ "role_id": role.id, "branch_id": asha.branch.id }],
            }))
            .await;
        response.assert_created();
        let mut answer = response.json().clone();
        answer["data"]["id"] = json!(0);
        answers.push(answer);
    }
    assert_eq!(answers[0], answers[1]);
    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);

    let list = app.get("/api/v1/members").acting_as(&asha.admin).await;
    list.assert_json_path("data.2.name", "Mira")
        .assert_json_path("data.2.roles.0.branch_id", asha.branch.id);
    // The identity keeps its own name...
    assert_eq!(User::find_or_fail(birch.admin.id).await?.name, "Admin");

    app.post("/api/v1/members")
        .acting_as(&asha.admin)
        .json(json!({ "name": "Mira", "email": "NEW@asha.example", "roles": [] }))
        .await
        .assert_unprocessable()
        .assert_json_path("field_errors.email.0", "This person is already a member.");

    Ok(())
}

#[laravel::test]
async fn the_last_person_who_manages_users_stays(app: Application) -> laravel::Result<()> {
    let asha = tenant("asha").await?;
    let admin = asha.admin_membership().await?;
    let path = format!("/api/v1/members/{}", admin.id);

    for body in [json!({ "status": "disabled" }), json!({ "roles": [] })] {
        app.patch(&path)
            .acting_as(&asha.admin)
            .json(body)
            .await
            .assert_conflict();
    }
    app.get("/api/v1/members").acting_as(&asha.admin).await.assert_ok();

    asha.member("Tenant admin", None).await?;
    app.patch(&path)
        .acting_as(&asha.admin)
        .json(json!({ "roles": [] }))
        .await
        .assert_no_content();
    app.get("/api/v1/members")
        .acting_as(&asha.admin)
        .await
        .assert_forbidden();

    Ok(())
}
