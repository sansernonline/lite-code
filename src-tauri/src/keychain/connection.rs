use super::{KeychainError, SecretStore};
use serde::Serialize;
use uuid::Uuid;
use zeroize::Zeroizing;

/// Product limit, in code points (the same unit `maskSecret` in mask.ts counts).
pub const MAX_SECRET_CHARS: usize = 1024;
/// Windows Credential Manager caps a credential blob at 2560 bytes of UTF-16 (CRED_MAX_CREDENTIAL_BLOB_SIZE).
pub const MAX_SECRET_UTF16_UNITS: usize = 1280;
// Service names from DATA-DICTIONARY 9.1: secrets saved before the 2026-12-14 rename sit under the old name.
const SERVICE: &str = "lite-code";
const LEGACY_SERVICE: &str = "agent-desk";
const MIN_HINT_SECRET_CHARS: usize = 12;
const HINT_CHARS: usize = 4;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretSet {
    pub has_secret: bool,
    pub secret_hint: String,
}

/// `…` + last 4 characters (API-SPEC secretHint). Mirrors `maskSecret` in src/core/secrets/mask.ts.
pub fn secret_hint(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() < MIN_HINT_SECRET_CHARS {
        return "[redacted]".to_string();
    }
    format!(
        "…{}",
        chars[chars.len() - HINT_CHARS..].iter().collect::<String>()
    )
}

pub fn set_connection_secret(
    store: &dyn SecretStore,
    connection_id: &str,
    secret: &str,
) -> Result<SecretSet, KeychainError> {
    let secret = secret.trim();
    if !is_connection_id(connection_id) {
        return Err(KeychainError::InvalidKey);
    }
    if !is_valid_secret(secret) {
        return Err(KeychainError::InvalidSecret);
    }
    store.set(&api_key_entry(connection_id), secret)?;
    Ok(SecretSet {
        has_secret: true,
        secret_hint: secret_hint(secret),
    })
}

/// Entry name of a connection's key (DATA-DICTIONARY 9.1).
pub(crate) fn api_key_entry(connection_id: &str) -> String {
    format!("conn/{connection_id}/api-key")
}

/// The app's keychain: new name first, copies from the old name on first read.
pub fn app_secret_store() -> super::MigratingStore<super::OsKeychain, super::OsKeychain> {
    super::MigratingStore::new(
        super::OsKeychain::new(SERVICE),
        super::OsKeychain::new(LEGACY_SERVICE),
    )
}

fn is_valid_secret(secret: &str) -> bool {
    !secret.is_empty()
        && secret.chars().count() <= MAX_SECRET_CHARS
        && secret.encode_utf16().count() <= MAX_SECRET_UTF16_UNITS
}

/// Only the form the app writes. Windows entry names ignore case, so any other spelling of an id
/// would name the same key from a record that does not own it.
pub(crate) fn is_connection_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|parsed| parsed.to_string() == id)
}

#[tauri::command]
pub fn connection_set_secret(
    connection_id: String,
    secret: String,
) -> Result<SecretSet, KeychainError> {
    let secret = Zeroizing::new(secret);
    set_connection_secret(&app_secret_store(), &connection_id, &secret)
}
