use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Proxies {
    /// The networks of the proxies in front of the API, separated by commas, or `*` when only one proxy can reach it.
    /// Without it every request seems to come from the proxy, and everybody shares one sign-in limit.
    #[env("TRUSTED_PROXIES")]
    pub trusted: Option<String>,
}
