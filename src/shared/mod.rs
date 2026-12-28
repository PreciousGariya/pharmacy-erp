//! Rules that every kind of document shares.
pub mod files;
pub mod idempotency;
pub mod money;
pub mod sequences;
pub mod signature;
pub mod table;

/// A search term for `LIKE` that matches the text anywhere, with its wildcards taken literally.
pub fn contains(term: &str) -> String {
    let escaped = term
        .trim()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");

    format!("%{escaped}%")
}
