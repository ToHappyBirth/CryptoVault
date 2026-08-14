use ring::hmac;
use ring::pbkdf2;
use ring::rand::{SecureRandom, SystemRandom};
use std::num::NonZeroU32;

pub const SALT_SIZE: usize = 16;
pub const NONCE_SIZE: usize = 12;
pub const KEY_SIZE: usize = 32;
pub const PBKDF2_ITERATIONS: u32 = 600_000;
pub const TAG_SIZE: usize = 16;

pub fn generate_salt() -> [u8; SALT_SIZE] {
    let rng = SystemRandom::new();
    let mut salt = [0u8; SALT_SIZE];
    rng.fill(&mut salt).expect("CSPRNG failure");
    salt
}

pub fn generate_nonce() -> [u8; NONCE_SIZE] {
    let rng = SystemRandom::new();
    let mut nonce = [0u8; NONCE_SIZE];
    rng.fill(&mut nonce).expect("CSPRNG failure");
    nonce
}

pub fn derive_key(password: &[u8], salt: &[u8]) -> [u8; KEY_SIZE] {
    let mut key = [0u8; KEY_SIZE];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(PBKDF2_ITERATIONS).unwrap(),
        salt,
        password,
        &mut key,
    );
    key
}

pub fn generate_password_verifier(key: &[u8; KEY_SIZE]) -> [u8; 32] {
    let hmac_key = hmac::Key::new(hmac::HMAC_SHA256, key);
    let tag = hmac::sign(&hmac_key, b"CVAULT_PASSWORD_VERIFY_V1");
    let mut result = [0u8; 32];
    result.copy_from_slice(tag.as_ref());
    result
}

pub fn verify_password_verifier(key: &[u8; KEY_SIZE], verifier: &[u8; 32]) -> bool {
    let hmac_key = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::verify(&hmac_key, b"CVAULT_PASSWORD_VERIFY_V1", verifier).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_key_deterministic() {
        let password = b"test_password";
        let salt = b"0123456789abcdef";
        let key1 = derive_key(password, salt);
        let key2 = derive_key(password, salt);
        assert_eq!(key1, key2);
    }

    #[test]
    fn test_derive_key_different_password() {
        let salt = b"0123456789abcdef";
        let key1 = derive_key(b"password1", salt);
        let key2 = derive_key(b"password2", salt);
        assert_ne!(key1, key2);
    }

    #[test]
    fn test_derive_key_different_salt() {
        let password = b"test_password";
        let salt1 = b"0123456789abcdef";
        let salt2 = b"fedcba9876543210";
        let key1 = derive_key(password, salt1);
        let key2 = derive_key(password, salt2);
        assert_ne!(key1, key2);
    }

    #[test]
    fn test_generate_salt_length() {
        let salt = generate_salt();
        assert_eq!(salt.len(), SALT_SIZE);
    }

    #[test]
    fn test_generate_salt_unique() {
        let salt1 = generate_salt();
        let salt2 = generate_salt();
        assert_ne!(salt1, salt2);
    }

    #[test]
    fn test_generate_nonce_length() {
        let nonce = generate_nonce();
        assert_eq!(nonce.len(), NONCE_SIZE);
    }

    #[test]
    fn test_password_verifier_consistency() {
        let password = b"test_password";
        let salt = generate_salt();
        let key = derive_key(password, &salt);
        let verifier = generate_password_verifier(&key);
        assert!(verify_password_verifier(&key, &verifier));
    }

    #[test]
    fn test_password_verifier_wrong_key() {
        let key1 = derive_key(b"pass1", b"0123456789abcdef");
        let key2 = derive_key(b"pass2", b"0123456789abcdef");
        let verifier = generate_password_verifier(&key1);
        assert!(!verify_password_verifier(&key2, &verifier));
    }

    #[test]
    fn test_key_size() {
        let key = derive_key(b"pass", b"0123456789abcdef");
        assert_eq!(key.len(), KEY_SIZE);
    }
}
