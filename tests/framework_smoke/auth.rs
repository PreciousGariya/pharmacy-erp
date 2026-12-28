use app::modules::users::User;
use laravel::auth::{Auth, Authenticate};
use laravel::hash::Password;
use laravel::http::NoContent;
use laravel::model::create;
use laravel::prelude::*;
use laravel::testing::prelude::*;

#[laravel::input]
#[validate(anyone)]
struct Login {
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
}

async fn login(auth: Auth<User>, form: Valid<Login>) -> laravel::Result<NoContent> {
    auth.attempt(&form.email, &form.password).await?;

    Ok(NoContent)
}

async fn logout(auth: Auth<User>) -> laravel::Result<NoContent> {
    auth.logout().await?;

    Ok(NoContent)
}

fn app_with_login() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            // `api` routes have no session until the browser holds its cookie, so login is a `web` route...
            routing.web(|route: &mut Router| {
                route.post("/api/v1/smoke/login", login);
            });
            routing.api(|route: &mut Router| {
                route.middleware(Authenticate).group(|route| {
                    route.get("/smoke/me", async |Authenticated(user): Authenticated<User>| {
                        user.email.clone()
                    });
                    route.post("/smoke/logout", logout);
                });
            });
        })
        .refresh_database()
        .create()
}

#[laravel::test(app = app_with_login)]
async fn a_session_starts_at_login_and_ends_at_logout(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "asha@example.test", password: "correct-horse" }).await?;

    app.get("/api/v1/smoke/me").await.assert_unauthorized();

    app.post("/api/v1/smoke/login")
        .json(json!({ "email": "asha@example.test", "password": "wrong" }))
        .await
        .assert_unprocessable()
        .assert_guest();

    let session = app
        .post("/api/v1/smoke/login")
        .json(json!({ "email": "asha@example.test", "password": "correct-horse" }))
        .await;
    session.assert_no_content();

    app.get("/api/v1/smoke/me")
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_see("asha@example.test");

    app.post("/api/v1/smoke/logout")
        .with_cookies_from(&session)
        .header("sec-fetch-site", "same-site")
        .await
        .assert_forbidden()
        .assert_header("X-CSRF-Error", "token-mismatch");

    app.post("/api/v1/smoke/logout")
        .with_cookies_from(&session)
        .await
        .assert_no_content();

    // The server forgot the session, so replaying its cookie fails...
    app.get("/api/v1/smoke/me")
        .with_cookies_from(&session)
        .await
        .assert_unauthorized();

    Ok(())
}
