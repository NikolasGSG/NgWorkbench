//! O-09 / D-030 key management. Raw 32-byte SQLCipher keys; the client key lives
//! in the macOS Keychain (keyring), the server key in a 0600 file (S2). This
//! module generates/loads/rotates keys; it never logs them or stores them in the
//! database. Key loss makes a store unrecoverable (explicit user warning).

use rusqlite::Connection;

use crate::error::{AppError, AppResult, ErrorKind};

pub const KEY_LEN: usize = 32;

/// Generate a cryptographically secure raw 256-bit key from the OS CSPRNG.
pub fn generate_raw_key() -> AppResult<[u8; KEY_LEN]> {
    let mut key = [0u8; KEY_LEN];
    getrandom::fill(&mut key)
        .map_err(|e| AppError::new(ErrorKind::Io, format!("key generation failed: {e}")))?;
    Ok(key)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hex_decode(s: &str) -> AppResult<Vec<u8>> {
    if !s.is_ascii() || s.len() % 2 != 0 {
        return Err(AppError::new(
            ErrorKind::Validation,
            "hex key must be ASCII with even length",
        ));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| {
                AppError::new(ErrorKind::Validation, "hex key has non-hex characters")
            })
        })
        .collect()
}

/// Platform secret store boundary. The client uses macOS Keychain; tests use an
/// in-memory store so the headless suite never prompts for Keychain access.
pub trait SecretStore {
    fn get(&self, service: &str, account: &str) -> AppResult<Option<String>>;
    fn set(&self, service: &str, account: &str, secret: &str) -> AppResult<()>;
    fn delete(&self, service: &str, account: &str) -> AppResult<()>;
}

/// macOS Keychain-backed store (Keychain Services via the keyring crate).
pub struct KeychainStore;

impl SecretStore for KeychainStore {
    fn get(&self, service: &str, account: &str) -> AppResult<Option<String>> {
        let entry = keyring::Entry::new(service, account)
            .map_err(|e| AppError::new(ErrorKind::Io, format!("keychain entry: {e}")))?;
        match entry.get_password() {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::new(ErrorKind::Io, format!("keychain read: {e}"))),
        }
    }
    fn set(&self, service: &str, account: &str, secret: &str) -> AppResult<()> {
        let entry = keyring::Entry::new(service, account)
            .map_err(|e| AppError::new(ErrorKind::Io, format!("keychain entry: {e}")))?;
        entry
            .set_password(secret)
            .map_err(|e| AppError::new(ErrorKind::Io, format!("keychain write: {e}")))
    }
    fn delete(&self, service: &str, account: &str) -> AppResult<()> {
        let entry = keyring::Entry::new(service, account)
            .map_err(|e| AppError::new(ErrorKind::Io, format!("keychain entry: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::new(ErrorKind::Io, format!("keychain delete: {e}"))),
        }
    }
}

/// Load the raw key from the store, or generate and persist a new one on first
/// run. A stored secret of the wrong length is a Validation error, never used.
pub fn load_or_create_key(
    store: &dyn SecretStore,
    service: &str,
    account: &str,
) -> AppResult<[u8; KEY_LEN]> {
    if let Some(hex) = store.get(service, account)? {
        let bytes = hex_decode(&hex)?;
        if bytes.len() != KEY_LEN {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("stored key must be {KEY_LEN} bytes, got {}", bytes.len()),
            ));
        }
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(&bytes);
        Ok(key)
    } else {
        let key = generate_raw_key()?;
        store.set(service, account, &hex_encode(&key))?;
        Ok(key)
    }
}

/// Rotate the SQLCipher key of an open connection (PRAGMA rekey). The caller
/// persists the new key to the secret store only after this succeeds.
pub fn rotate_key(conn: &Connection, new_key: &[u8; KEY_LEN]) -> AppResult<()> {
    conn.execute_batch(&format!("PRAGMA rekey = \"x'{}\";", hex_encode(new_key)))?;
    Ok(())
}