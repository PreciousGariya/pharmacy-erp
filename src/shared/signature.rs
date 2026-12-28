//! HMAC-SHA256 signatures of messages between servers, in hexadecimal.
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

fn keyed(secret: &str) -> laravel::Result<Hmac<Sha256>> {
    Hmac::new_from_slice(secret.as_bytes()).map_err(|_| laravel::Error::msg("the secret can't be a key"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn sign(secret: &str, message: &[u8]) -> laravel::Result<String> {
    let mut mac = keyed(secret)?;
    mac.update(message);

    Ok(hex(&mac.finalize().into_bytes()))
}

pub fn is_signed(secret: &str, message: &[u8], signature: &str) -> laravel::Result<bool> {
    let bytes: Option<Vec<u8>> = (0..signature.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(signature.get(at..at + 2)?, 16).ok())
        .collect();
    let mut mac = keyed(secret)?;
    mac.update(message);

    // Takes the same time wherever the first difference is...
    Ok(bytes.is_some_and(|bytes| mac.verify_slice(&bytes).is_ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_message_carries_its_signature() {
        let signature = sign("secret", b"body").unwrap();
        // From `printf body | openssl dgst -sha256 -hmac secret`...
        assert_eq!(
            signature,
            "dc46983557fea127b43af721467eb9b3fde2338fe3e14f51952aa8478c13d355"
        );
        assert!(is_signed("secret", b"body", &signature).unwrap());
        for (secret, body, signature) in [
            ("other", b"body", signature.as_str()),
            ("secret", b"bodY", &signature),
            ("secret", b"body", &signature[2..]),
            ("secret", b"body", ""),
            ("secret", b"body", "zz"),
            ("secret", b"body", "é"),
        ] {
            assert!(!is_signed(secret, body, signature).unwrap(), "{signature}");
        }
    }
}
