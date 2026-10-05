use serde::{Serialize, Serializer};

/// Deliberately payload-free: keyring errors can carry secret bytes (`BadEncoding`),
/// so only a classification crosses this boundary (NFR-SEC-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeychainError {
    Unavailable,
    InvalidKey,
    InvalidSecret,
    Failed,
}

impl KeychainError {
    fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "keychain_unavailable",
            Self::InvalidKey => "invalid_key",
            Self::InvalidSecret => "invalid_secret",
            Self::Failed => "keychain_failed",
        }
    }
}

impl std::fmt::Display for KeychainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for KeychainError {}

impl Serialize for KeychainError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}
