use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};

use crate::error::VaultError;
use crate::kdf::{generate_nonce, KEY_SIZE, TAG_SIZE};

pub fn encrypt_chunk(key: &[u8; KEY_SIZE], plaintext: &[u8]) -> Result<Vec<u8>, VaultError> {
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|e| VaultError::Encryption(format!("key error: {e}")))?;
    let key = LessSafeKey::new(unbound);
    let nonce_bytes = generate_nonce();
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let mut in_out = Vec::from(plaintext);
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
        .map_err(|e| VaultError::Encryption(format!("seal error: {e}")))?;

    let mut output = Vec::with_capacity(nonce_bytes.len() + in_out.len());
    output.extend_from_slice(&nonce_bytes);
    output.extend_from_slice(&in_out);
    Ok(output)
}

pub fn decrypt_chunk(
    key: &[u8; KEY_SIZE],
    encrypted_data: &[u8],
) -> Result<Vec<u8>, VaultError> {
    if encrypted_data.len() < crate::kdf::NONCE_SIZE + 1 {
        return Err(VaultError::InvalidFormat("encrypted chunk too short".into()));
    }

    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|e| VaultError::Encryption(format!("key error: {e}")))?;
    let key = LessSafeKey::new(unbound);

    let nonce_bytes: [u8; crate::kdf::NONCE_SIZE] = encrypted_data[..crate::kdf::NONCE_SIZE]
        .try_into()
        .map_err(|_| VaultError::Encryption("invalid nonce".into()))?;
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);

    let ciphertext_with_tag = &encrypted_data[crate::kdf::NONCE_SIZE..];
    let mut buf = ciphertext_with_tag.to_vec();
    let plaintext_len = buf.len().saturating_sub(TAG_SIZE);
    key.open_in_place(nonce, Aad::empty(), &mut buf)
        .map_err(|_| VaultError::TagVerificationFailed(0))?;
    buf.truncate(plaintext_len);
    Ok(buf)
}

/// 验证密码正确性 - 通过检查文件头中的密码验证标记
pub fn verify_password(
    key: &[u8; KEY_SIZE],
    verifier: &[u8; 32],
) -> Result<bool, VaultError> {
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|e| VaultError::Encryption(format!("key error: {e}")))?;
    let key = LessSafeKey::new(unbound);

    let nonce_bytes = &verifier[..crate::kdf::NONCE_SIZE];
    let nonce = Nonce::assume_unique_for_key(
        nonce_bytes.try_into().map_err(|_| VaultError::Encryption("invalid nonce".into()))?
    );
    let encrypted = &verifier[crate::kdf::NONCE_SIZE..];

    key.open_in_place(nonce, Aad::empty(), encrypted.to_vec().as_mut())
        .map(|_| true)
        .map_err(|_| VaultError::WrongPassword)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kdf::{derive_key, generate_salt};

    fn make_key(password: &[u8]) -> [u8; KEY_SIZE] {
        let salt = generate_salt();
        derive_key(password, &salt)
    }

    #[test]
    fn test_encrypt_decrypt_empty() {
        let key = make_key(b"test");
        let encrypted = encrypt_chunk(&key, b"").unwrap();
        let decrypted = decrypt_chunk(&key, &encrypted).unwrap();
        assert!(decrypted.is_empty());
    }

    #[test]
    fn test_encrypt_decrypt_small() {
        let key = make_key(b"test");
        let plaintext = b"Hello, World!";
        let encrypted = encrypt_chunk(&key, plaintext).unwrap();
        let decrypted = decrypt_chunk(&key, &encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_decrypt_1kb() {
        let key = make_key(b"test");
        let plaintext = vec![0xAB; 1024];
        let encrypted = encrypt_chunk(&key, &plaintext).unwrap();
        let decrypted = decrypt_chunk(&key, &encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_decrypt_1mb() {
        let key = make_key(b"test");
        let plaintext = vec![0xCD; 1024 * 1024];
        let encrypted = encrypt_chunk(&key, &plaintext).unwrap();
        let decrypted = decrypt_chunk(&key, &encrypted).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_wrong_key_fails() {
        let key1 = make_key(b"password1");
        let key2 = make_key(b"password2");
        let encrypted = encrypt_chunk(&key1, b"secret").unwrap();
        let result = decrypt_chunk(&key2, &encrypted);
        assert!(result.is_err());
    }

    #[test]
    fn test_tampered_data_fails() {
        let key = make_key(b"test");
        let mut encrypted = encrypt_chunk(&key, b"secret").unwrap();
        if encrypted.len() > 20 {
            encrypted[20] ^= 0x01;
        }
        let result = decrypt_chunk(&key, &encrypted);
        assert!(result.is_err());
    }

    #[test]
    fn test_encrypt_produces_nonce_tag() {
        let key = make_key(b"test");
        let encrypted = encrypt_chunk(&key, b"data").unwrap();
        assert!(encrypted.len() > crate::kdf::NONCE_SIZE + TAG_SIZE);
    }
}
