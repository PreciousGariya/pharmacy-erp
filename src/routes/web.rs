use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::modules::auth::{handlers as auth, two_factor};

/// Routes a guest needs. They are in the `web` group because `api` routes have no session until
/// the browser holds its cookie (ADR-001).
pub fn routes(route: &mut Router) {
    route.prefix("/api/v1").group(|route| {
        route.get("/csrf-cookie", async || StatusCode::NO_CONTENT);
        route
            .middleware(Throttle::per_minute(30).bucket("guest-auth"))
            .group(|route| {
                route.post("/auth/login", auth::login);
                route.post("/auth/two-factor-challenge", two_factor::challenge);
                route.post("/auth/forgot-password", auth::forgot_password);
                route.post("/auth/reset-password", auth::reset_password);
            });
    });

    route.get("/reset-password/{token}", auth::reset_page);
    route.get("/two-factor-challenge", two_factor::challenge_page);
}
