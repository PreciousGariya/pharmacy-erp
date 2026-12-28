use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::config::database::connection;

/// Create a fresh application for tests, on an isolated copy of the database in `.env`.
pub fn create() -> Application {
    configure().refresh_database().create()
}

/// The test configuration without database isolation. Tests that need real commits across
/// connections add their own database.
/// Signs the pretend payment provider's messages in tests.
pub const GATEWAY_SECRET: &str = "sandbox-secret-for-tests";

pub fn configure() -> ApplicationBuilder {
    crate::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([
        ("APP_ENV", "testing"),
        ("APP_DEBUG", "true"),
        ("BCRYPT_ROUNDS", "4"),
        ("CACHE_STORE", "memory"),
        ("MAIL_MAILER", "log"),
        ("GATEWAY_SANDBOX_SECRET", GATEWAY_SECRET),
        // The assistant is set up, but nothing listens there, so no test can reach a real provider...
        ("AI_PROVIDER", "anthropic"),
        ("ANTHROPIC_API_KEY", "not-a-key"),
        ("ANTHROPIC_BASE_URL", "http://127.0.0.1:9"),
        ("QUEUE_CONNECTION", "sync"),
        ("SESSION_DRIVER", "memory"),
    ])
}

/// Commits for real, for behavior that spans connections. The database's name is the configured one
/// plus `suffix`, so `migrate:fresh` can't touch development data.
pub fn committed(builder: ApplicationBuilder, suffix: &'static str) -> ApplicationBuilder {
    builder.with_config(move |config, env| {
        let url: String = env.get("DATABASE_URL").expect("DATABASE_URL is set");
        assert!(!url.contains('?'), "a suffix can't follow URL options");
        config
            .database
            .add_connection("mysql", connection(&format!("{url}_smoke_{suffix}")));
    })
}
