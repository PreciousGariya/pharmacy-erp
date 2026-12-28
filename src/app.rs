use laravel::foundation::ApplicationBuilder;
use laravel::{Application, model};

use crate::config::proxies::Proxies;
use crate::modules::audit;
use crate::modules::users::User;
use crate::{errors, routes};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .api_prefix("/api/v1")
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            if let Some(trusted) = &config.section::<Proxies>().trusted {
                middleware.trust_proxies(trusted.split(',').map(str::trim).filter(|proxy| !proxy.is_empty()));
                // The host comes from the `Host` header alone...
                middleware.trust_forwarded_headers(["X-Forwarded-For", "X-Forwarded-Proto"]);
            }
            // The Vue app signs in with a session cookie, which also turns on CSRF checks...
            middleware.stateful_api();
            middleware.append(audit::capture_origin);
        })
        .with_errors(|handler, _| errors::configure(handler))
}

pub fn create() -> Application {
    configure().create()
}
