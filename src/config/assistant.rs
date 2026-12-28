use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Assistant {
    /// The provider that reads documents, such as `anthropic` or `ollama`. Without one the assistant is off, even
    /// when the server has a provider's key.
    #[env("AI_PROVIDER")]
    pub provider: Option<String>,
}
