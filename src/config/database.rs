use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    // The framework's own default is another connection, which would run without the isolation below...
    database.default = "mysql".into();
    database
        .add_connection("mysql", connection("mysql://pharmacy@127.0.0.1:3309/pharmacy"))
        .apply_env(env);

    database
}

/// MySQL's default isolation shows a transaction the data from before it waited for a lock. Postings
/// must see what the transaction they waited for did (ADR-003).
pub fn connection(url: &str) -> ConnectionConfig {
    ConnectionConfig::new(url).initialize("SET SESSION TRANSACTION ISOLATION LEVEL READ COMMITTED")
}
