//! Security primitives: Argon2id password hashing, AES-256-GCM AEAD, HMAC-SHA256 blind indexing,
//! SHA-256 digests, OS CSPRNG, recovery code generation, and PII masking.

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::password_hash::PasswordHasher;
use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordVerifier, Version};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Minimum allowed length for local user passwords (updated per owner request).
pub const MIN_PASSWORD_LENGTH: usize = 8;

/// Minimum allowed length for local usernames (Master Prompt Section 6).
pub const MIN_USERNAME_LENGTH: usize = 4;

/// Default Argon2id memory parameter in KiB for backup encryption (64 MiB).
pub const DEFAULT_BACKUP_ARGON2_MEM_KIB: u32 = 65_536;

/// Default Argon2id iteration count for backup encryption.
pub const DEFAULT_BACKUP_ARGON2_ITERATIONS: u32 = 3;

/// Default Argon2id parallelism for backup encryption.
pub const DEFAULT_BACKUP_ARGON2_PARALLELISM: u32 = 4;

/// Security operation errors.
#[derive(Debug, thiserror::Error)]
pub enum SecurityError {
    /// Username or password failed policy validation.
    #[error("{0}")]
    Policy(String),
    /// Password hashing or verification failure.
    #[error("Password hashing error")]
    PasswordHash,
    /// Invalid KDF parameter bounds.
    #[error("Invalid KDF parameters")]
    InvalidKdfParams,
    /// OS random generator failure.
    #[error("OS CSPRNG error")]
    Random,
    /// Authenticated encryption/decryption failure (wrong key or tampered data).
    #[error("Authentication or encryption failed")]
    Crypto,
}

/// Validates a local username (`>= 4` chars, alphanumeric/underscore/dot/hyphen).
///
/// # Errors
/// Returns [`SecurityError::Policy`] when invalid.
pub fn validate_username(username: &str) -> Result<(), SecurityError> {
    let trimmed = username.trim();
    if trimmed.len() < MIN_USERNAME_LENGTH || trimmed.len() > 64 {
        return Err(SecurityError::Policy(
            "Username must be between 4 and 64 characters".to_owned(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    {
        return Err(SecurityError::Policy(
            "Username may only contain letters, numbers, '_', '.', or '-'".to_owned(),
        ));
    }
    Ok(())
}

/// Validates password minimum policy (`>= 8` characters).
///
/// # Errors
/// Returns [`SecurityError::Policy`] when invalid.
pub fn validate_password(password: &str) -> Result<(), SecurityError> {
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Err(SecurityError::Policy(
            "Password must be at least 8 characters".to_owned(),
        ));
    }
    Ok(())
}

/// Fills `buf` using the operating system cryptographic RNG (`getrandom`).
///
/// # Errors
/// Returns [`SecurityError::Random`] on OS RNG failure.
pub fn fill_random_bytes(buf: &mut [u8]) -> Result<(), SecurityError> {
    getrandom::fill(buf).map_err(|_| SecurityError::Random)
}

/// Generates a random hex token of `num_bytes * 2` characters.
///
/// # Errors
/// Returns [`SecurityError::Random`] on OS RNG failure.
pub fn generate_random_hex(num_bytes: usize) -> Result<String, SecurityError> {
    let mut buf = Zeroizing::new(vec![0u8; num_bytes]);
    fill_random_bytes(&mut buf)?;
    Ok(hex_encode(&buf))
}

/// Generates a human-friendly one-time admin recovery code (e.g., `XXXX-XXXX-XXXX-XXXX`).
///
/// # Errors
/// Returns [`SecurityError::Random`] on OS RNG failure.
pub fn generate_recovery_code() -> Result<String, SecurityError> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // unambiguous chars
    let mut raw = Zeroizing::new([0u8; 16]);
    fill_random_bytes(raw.as_mut())?;
    let mut out = String::with_capacity(19);
    for (idx, b) in raw.iter().enumerate() {
        if idx > 0 && idx % 4 == 0 {
            out.push('-');
        }
        out.push(ALPHABET[(*b as usize) % ALPHABET.len()] as char);
    }
    Ok(out)
}

/// Hashes a password with Argon2id and a unique random salt, returning a PHC string.
///
/// # Errors
/// Returns [`SecurityError::PasswordHash`] if hashing fails.
pub fn hash_password(password: &str) -> Result<String, SecurityError> {
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes())
        .map_err(|_| SecurityError::PasswordHash)?;
    Ok(hash.to_string())
}

/// Verifies a plaintext password against a stored Argon2id PHC string.
#[must_use]
pub fn verify_password(password: &str, phc_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Derives a 256-bit symmetric key using Argon2id with validated explicit parameters.
///
/// # Errors
/// Returns [`SecurityError::InvalidKdfParams`] if parameters fall outside safe bounds.
pub fn derive_key_argon2id(
    password: &[u8],
    salt: &[u8],
    mem_kib: u32,
    iterations: u32,
    parallelism: u32,
) -> Result<Zeroizing<[u8; 32]>, SecurityError> {
    if !(16_384..=524_288).contains(&mem_kib)
        || !(1..=16).contains(&iterations)
        || !(1..=16).contains(&parallelism)
        || salt.len() < 16
    {
        return Err(SecurityError::InvalidKdfParams);
    }
    let params = Params::new(mem_kib, iterations, parallelism, Some(32))
        .map_err(|_| SecurityError::InvalidKdfParams)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(password, salt, key.as_mut())
        .map_err(|_| SecurityError::PasswordHash)?;
    Ok(key)
}

/// Encrypts `plaintext` with AES-256-GCM using explicit 96-bit `nonce` and `aad`.
/// Returns `ciphertext || 16-byte tag`.
///
/// # Errors
/// Returns [`SecurityError::Crypto`] if encryption fails.
pub fn aes256_gcm_encrypt(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, SecurityError> {
    let cipher = Aes256Gcm::new(key.into());
    let nonce_ref = Nonce::from(*nonce);
    cipher
        .encrypt(
            &nonce_ref,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| SecurityError::Crypto)
}

/// Decrypts and authenticates `ciphertext_with_tag` using AES-256-GCM.
///
/// # Errors
/// Returns [`SecurityError::Crypto`] if the key is wrong or data/AAD was tampered with.
pub fn aes256_gcm_decrypt(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ciphertext_with_tag: &[u8],
) -> Result<Vec<u8>, SecurityError> {
    let cipher = Aes256Gcm::new(key.into());
    let nonce_ref = Nonce::from(*nonce);
    cipher
        .decrypt(
            &nonce_ref,
            Payload {
                msg: ciphertext_with_tag,
                aad,
            },
        )
        .map_err(|_| SecurityError::Crypto)
}

/// Computes SHA-256 digest of `data`.
#[must_use]
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Computes lowercase hex SHA-256 digest of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&sha256_bytes(data))
}

/// Computes HMAC-SHA256 hex digest (used for blind-indexing guest ID numbers).
///
/// # Errors
/// Returns [`SecurityError::Crypto`] if key init fails.
pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> Result<String, SecurityError> {
    let mut mac =
        <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).map_err(|_| SecurityError::Crypto)?;
    mac.update(data);
    Ok(hex_encode(&mac.finalize().into_bytes()))
}

/// Encodes bytes as lowercase hexadecimal text.
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Masks an identification number so only the trailing four characters remain visible.
#[must_use]
pub fn mask_document_number(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 4 {
        return "*".repeat(chars.len());
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("****{tail}")
}

/// Validates that a manual payment reference does not resemble a raw 13–19 digit card PAN.
///
/// # Errors
/// Returns [`SecurityError::Policy`] if a raw card number pattern is detected.
pub fn reject_possible_card_pan(reference: &str) -> Result<(), SecurityError> {
    let digits: String = reference.chars().filter(char::is_ascii_digit).collect();
    if (13..=19).contains(&digits.len()) && luhn_check(&digits) {
        return Err(SecurityError::Policy(
            "Do not store full payment card numbers in reference fields".to_owned(),
        ));
    }
    Ok(())
}

fn luhn_check(digits: &str) -> bool {
    let mut sum = 0u32;
    let mut double = false;
    for ch in digits.chars().rev() {
        let Some(mut d) = ch.to_digit(10) else {
            return false;
        };
        if double {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        double = !double;
    }
    sum.is_multiple_of(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_sensitive_document_numbers() {
        assert_eq!(mask_document_number("900101-14-1234"), "****1234");
        assert_eq!(mask_document_number("AB12"), "****");
    }

    #[test]
    fn hashes_and_verifies_password_with_argon2id() {
        let hash = hash_password("CorrectHorseBatteryStaple!").expect("hash");
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("CorrectHorseBatteryStaple!", &hash));
        assert!(!verify_password("WrongPassword123!", &hash));
    }

    #[test]
    fn aes256_gcm_roundtrip_and_tamper_detection() {
        let key = [7u8; 32];
        let nonce = [3u8; 12];
        let aad = b"SCBAK-HEADER";
        let pt = b"confidential hospitality backup payload";
        let ct = aes256_gcm_encrypt(&key, &nonce, aad, pt).expect("encrypt");
        assert_eq!(
            aes256_gcm_decrypt(&key, &nonce, aad, &ct).expect("decrypt"),
            pt
        );
        assert!(aes256_gcm_decrypt(&key, &nonce, b"TAMPERED", &ct).is_err());
        let mut bad = ct.clone();
        bad[0] ^= 0x01;
        assert!(aes256_gcm_decrypt(&key, &nonce, aad, &bad).is_err());
    }

    #[test]
    fn rejects_card_pan_in_reference() {
        assert!(reject_possible_card_pan("4532 0151 1283 0366").is_err());
        assert!(reject_possible_card_pan("BANK-TRX-20261224-01").is_ok());
    }

    #[test]
    fn derives_kdf_key_and_rejects_bad_bounds() {
        let salt = [9u8; 32];
        let k1 = derive_key_argon2id(b"backup-pass-1234", &salt, 16_384, 1, 1).expect("derive");
        let k2 = derive_key_argon2id(b"backup-pass-1234", &salt, 16_384, 1, 1).expect("derive");
        assert_eq!(&*k1, &*k2);
        assert!(derive_key_argon2id(b"pw", &salt, 1024, 1, 1).is_err());
    }
}
