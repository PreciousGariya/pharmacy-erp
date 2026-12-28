use app::modules::users::User;
use laravel::auth::ResetPasswordEmail;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::{db, mail};

use crate::support::tenant;

const PASSWORD: &str = "a-long-password";

#[laravel::test]
async fn a_session_remembers_its_branch_and_ends_at_logout(app: Application) -> laravel::Result<()> {
    let mut asha = tenant("asha").await?;
    let north = asha.add_branch("NORTH").await?;
    update!(asha.admin { password: PASSWORD }).await?;

    let session = app
        .post("/api/v1/auth/login")
        .json(json!({ "email": "ADMIN@asha.example", "password": PASSWORD }))
        .await;
    session.assert_no_content();

    app.get("/api/v1/me")
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_json_path("context.tenant.slug", "asha")
        .assert_json_path("context.branch_id", asha.branch.id);
    app.put("/api/v1/me/context")
        .with_cookies_from(&session)
        .json(json!({ "tenant_id": asha.tenant.id, "branch_id": north.id }))
        .await
        .assert_no_content();
    app.get("/api/v1/me")
        .with_cookies_from(&session)
        .await
        .assert_json_path("context.branch_id", north.id);

    app.post("/api/v1/auth/logout")
        .with_cookies_from(&session)
        .await
        .assert_no_content();
    app.get("/api/v1/me")
        .with_cookies_from(&session)
        .await
        .assert_unauthorized();

    for action in ["auth.signed_in", "auth.signed_out"] {
        app.assert_database_has("audit_events", json!({ "action": action, "tenant_id": asha.tenant.id }))
            .await;
    }

    Ok(())
}

#[laravel::test]
async fn guessing_a_password_is_audited_and_throttled(app: Application) -> laravel::Result<()> {
    let mut asha = tenant("asha").await?;
    update!(asha.admin { password: PASSWORD }).await?;
    let guess = async || {
        app.post("/api/v1/auth/login")
            .json(json!({ "email": "admin@asha.example", "password": "wrong" }))
            .await
    };

    for _ in 0..5 {
        guess()
            .await
            .assert_unprocessable()
            .assert_json_path("code", "validation_failed");
    }
    guess()
        .await
        .assert_too_many_requests()
        .assert_json_path("code", "too_many_requests");
    app.assert_database_has(
        "audit_events",
        json!({ "action": "auth.sign_in_failed", "target_id": asha.admin.id }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_reset_link_sets_a_new_password_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    tenant("asha").await?;

    for email in ["admin@asha.example", "nobody@asha.example"] {
        app.post("/api/v1/auth/forgot-password")
            .json(json!({ "email": email }))
            .await
            .assert_no_content();
    }
    let emails = mail.queued::<ResetPasswordEmail>();
    assert_eq!(emails.len(), 1);

    let token = &emails[0].mailable().token;
    let reset = async |password: &str| {
        app.post("/api/v1/auth/reset-password")
            .json(json!({
                "token": token, "email": "admin@asha.example",
                "password": password, "password_confirmation": password,
            }))
            .await
    };
    reset("short").await.assert_unprocessable();
    reset(PASSWORD).await.assert_no_content();
    reset("another-long-password").await.assert_unprocessable();

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "admin@asha.example", "password": PASSWORD }))
        .await
        .assert_no_content();

    Ok(())
}

#[laravel::test]
async fn an_authenticator_becomes_the_second_step_of_signing_in(app: Application) -> laravel::Result<()> {
    let mut asha = tenant("asha").await?;
    update!(asha.admin { password: PASSWORD }).await?;
    let login = async || {
        app.post("/api/v1/auth/login")
            .json(json!({ "email": "admin@asha.example", "password": PASSWORD }))
            .await
    };

    let session = login().await;
    session.assert_no_content();
    // Signing in isn't enough to touch the second factor...
    app.post("/api/v1/me/two-factor")
        .with_cookies_from(&session)
        .await
        .assert_status(423)
        .assert_json_path("code", "password_required");
    app.post("/api/v1/auth/confirm-password")
        .with_cookies_from(&session)
        .json(json!({ "password": "wrong" }))
        .await
        .assert_unprocessable();
    app.post("/api/v1/auth/confirm-password")
        .with_cookies_from(&session)
        .json(json!({ "password": PASSWORD }))
        .await
        .assert_no_content();
    let setup = app.post("/api/v1/me/two-factor").with_cookies_from(&session).await;
    setup.assert_no_content();
    let confirmed = app
        .post("/api/v1/me/two-factor/confirm")
        .with_cookies_from(&session)
        .json(json!({ "code": setup.two_factor_code() }))
        .await;
    confirmed.assert_no_content();

    let user = User::find_or_fail(asha.admin.id).await?;
    let recovery_code = user.two_factor.as_ref().unwrap().recovery_codes()[0].to_string();
    app.assert_database_missing("users", json!({ "id": user.id, "two_factor": null }))
        .await;

    let challenged = login().await;
    challenged.assert_ok().assert_json_path("two_factor", true);
    app.get("/api/v1/me")
        .with_cookies_from(&challenged)
        .await
        .assert_unauthorized();
    let answer = async |code: &str| {
        app.post("/api/v1/auth/two-factor-challenge")
            .with_cookies_from(&challenged)
            .json(json!({ "code": code }))
            .await
    };
    answer("000000").await.assert_unprocessable();
    let signed_in = answer(&recovery_code).await;
    signed_in.assert_no_content();
    app.get("/api/v1/me")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_json_path("user.two_factor", true);

    // A recovery code works once...
    let again = login().await;
    app.post("/api/v1/auth/two-factor-challenge")
        .with_cookies_from(&again)
        .json(json!({ "code": recovery_code }))
        .await
        .assert_unprocessable();

    for action in ["auth.two_factor_enabled", "auth.two_factor_failed"] {
        app.assert_database_has("audit_events", json!({ "action": action, "target_id": user.id }))
            .await;
    }

    Ok(())
}

async fn address_of_a_failed_sign_in(app: &Application) -> laravel::Result<Option<String>> {
    tenant("asha").await?;
    app.post("/api/v1/auth/login")
        .header("x-forwarded-for", "198.51.100.1, 203.0.113.7")
        .json(json!({ "email": "admin@asha.example", "password": "wrong" }))
        .await
        .assert_unprocessable();

    Ok(
        db::query!("SELECT ip_address FROM audit_events ORDER BY id DESC LIMIT 1")
            .scalar::<Option<String>>()
            .await?
            .flatten(),
    )
}

#[laravel::test]
async fn a_client_cannot_choose_its_own_address(app: Application) -> laravel::Result<()> {
    let address = address_of_a_failed_sign_in(&app).await?.unwrap();
    assert!(
        !address.starts_with("198.") && !address.starts_with("203."),
        "{address}"
    );

    Ok(())
}

/// Sign-in limits and the audit trail need the client's address, not the proxy's.
#[laravel::test(app = behind_a_proxy)]
async fn a_trusted_proxy_tells_the_client_address(app: Application) -> laravel::Result<()> {
    // Only what the proxy itself saw, which it puts last...
    assert_eq!(address_of_a_failed_sign_in(&app).await?.as_deref(), Some("203.0.113.7"));

    Ok(())
}

fn behind_a_proxy() -> Application {
    app::testing::configure()
        .refresh_database()
        .with_env("TRUSTED_PROXIES", "*")
        .create()
}
