use super::{KeychainError, SecretStore};
use serde::Serialize;
use zeroize::Zeroizing;

/// Product limit, in code points (the same unit `maskSecret` in mask.ts counts).
pub const MAX_SECRET_CHARS: usize = 1024;
/// Windows Credential Manager caps a credential blob at 2560 bytes of UTF-16 (CRED_MAX_CREDENTIAL_BLOB_SIZE).
pub const MAX_SECRET_UTF16_UNITS: usize = 1280;
// Service name from DATA-DICTIONARY 9.1.
const SERVICE: &str = "agent-desk";
const MAX_ID_CHARS: usize = 64;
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
    if !is_valid_id(connection_id) {
        return Err(KeychainError::InvalidKey);
    }
    if !is_valid_secret(secret) {
        return Err(KeychainError::InvalidSecret);
    }
    store.set(&format!("conn/{connection_id}/api-key"), secret)?;
    Ok(SecretSet {
        has_secret: true,
        secret_hint: secret_hint(secret),
    })
}

fn is_valid_secret(secret: &str) -> bool {
    !secret.is_empty()
        && secret.chars().count() <= MAX_SECRET_CHARS
        && secret.encode_utf16().count() <= MAX_SECRET_UTF16_UNITS
}

fn is_valid_id(id: &str) -> bool {
    (1..=MAX_ID_CHARS).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[tauri::command]
pub fn connection_set_secret(
    connection_id: String,
    secret: String,
) -> Result<SecretSet, KeychainError> {
    let secret = Zeroizing::new(secret);
    set_connection_secret(&super::OsKeychain::new(SERVICE), &connection_id, &secret)
}
