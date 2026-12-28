//! Stored files with patient or business data. They are encrypted with `APP_KEY`.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::{crypt, storage};

/// Encrypting and encoding almost doubles a file.
const LARGEST_STORED: u64 = 64 * 1024 * 1024;

pub async fn put(path: &str, bytes: &[u8]) -> laravel::Result<()> {
    storage::put(path, crypt::encrypt_string(&STANDARD.encode(bytes))?).await?;

    Ok(())
}

pub async fn get(path: &str) -> laravel::Result<Vec<u8>> {
    let stored = storage::get_with_limit(path, LARGEST_STORED).await?;
    let encoded = crypt::decrypt_string(&String::from_utf8(stored.to_vec())?)?;

    Ok(STANDARD.decode(encoded)?)
}
