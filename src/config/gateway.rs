use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Gateway {
    /// Turns on the pretend payment provider, for tests. Ignored in production.
    #[env("GATEWAY_SANDBOX_SECRET")]
    pub sandbox_secret: Option<String>,
}
