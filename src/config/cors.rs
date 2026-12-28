use laravel::config;
use laravel::config::cors::{Allowed, Cors};

/// The Vue app is served from the API's own origin, so no other origin may read responses.
#[config::section]
fn cors() -> Cors {
    Cors {
        origins: Allowed::Only(Vec::new()),
        ..Cors::default()
    }
}
