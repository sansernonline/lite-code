//! OS keychain access (NFR-SEC-01/02). Secrets never leave Rust: the only command exposed
//! to the UI is `connection_set_secret`, which returns a masked hint, never the value.
pub mod connection;
mod error;
mod migrate;
mod os;
mod redact;

pub(crate) use connection::{api_key_entry, app_secret_store, is_connection_id};
pub use connection::{
    connection_set_secret, secret_hint, set_connection_secret, SecretSet, MAX_SECRET_CHARS,
    MAX_SECRET_UTF16_UNITS,
};
pub use error::KeychainError;
pub use migrate::MigratingStore;
pub use os::OsKeychain;
pub use redact::redact;
use zeroize::Zeroizing;

/// A secret value, wiped from memory on drop. `Debug` hides it so a stray `{:?}` or `dbg!` cannot leak it.
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(<hidden>)")
    }
}

/// Seam for FR-SRV-16: a server without an OS keychain adds a second implementation
/// (encrypted file store, master key from TPM or LITECODE_MASTER_KEY). Not built yet.
pub trait SecretStore {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError>;
    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError>;
    /// Deleting a missing key is not an error.
    fn delete(&self, key: &str) -> Result<(), KeychainError>;
}

#[cfg(test)]
pub(crate) mod test_keychain;
#[cfg(test)]
mod tests;
