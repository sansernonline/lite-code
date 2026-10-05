use super::{KeychainError, Secret, SecretStore};
use keyring::{Entry, Error};
use std::sync::Mutex;

// Windows Credential Manager can report a just-written credential as missing when threads call it
// concurrently (seen ~1 run in 10 in tests), so every OS call takes this lock.
static OS_CALL: Mutex<()> = Mutex::new(());

fn serialized<T>(call: impl FnOnce() -> T) -> T {
    let _guard = OS_CALL.lock().unwrap_or_else(|e| e.into_inner());
    call()
}

/// Windows Credential Manager, macOS Keychain or Linux Secret Service, chosen by the `keyring` crate.
pub struct OsKeychain {
    pub(super) service: String,
}

impl OsKeychain {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_string(),
        }
    }

    fn entry(&self, key: &str) -> Result<Entry, KeychainError> {
        Entry::new(&self.service, key).map_err(classify)
    }
}

impl SecretStore for OsKeychain {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError> {
        let entry = self.entry(key)?;
        serialized(|| entry.set_password(secret)).map_err(classify)
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError> {
        let entry = self.entry(key)?;
        match serialized(|| entry.get_password()) {
            Ok(value) => Ok(Some(Secret::new(value))),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(classify(e)),
        }
    }

    fn delete(&self, key: &str) -> Result<(), KeychainError> {
        let entry = self.entry(key)?;
        match serialized(|| entry.delete_credential()) {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(classify(e)),
        }
    }
}

pub(super) fn classify(e: Error) -> KeychainError {
    match e {
        Error::NoDefaultStore | Error::NoStorageAccess(_) => KeychainError::Unavailable,
        _ => KeychainError::Failed,
    }
}
