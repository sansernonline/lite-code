use super::{KeychainError, Secret, SecretStore};

/// Reads secrets saved under the old product name ("agent-desk") and copies them to the new one ("lite-code").
/// The old copy is kept, so a downgrade still works; changing a key writes only the new name, so an
/// old version keeps the old key. An explicit delete removes both, otherwise the next read would copy
/// a deleted secret back.
pub struct MigratingStore<N: SecretStore, L: SecretStore> {
    current: N,
    legacy: L,
}

impl<N: SecretStore, L: SecretStore> MigratingStore<N, L> {
    pub fn new(current: N, legacy: L) -> Self {
        Self { current, legacy }
    }
}

#[cfg(test)]
impl<N: SecretStore, L: SecretStore> MigratingStore<N, L> {
    pub fn current_for_test(&self) -> &N {
        &self.current
    }
    pub fn legacy_for_test(&self) -> &L {
        &self.legacy
    }
}

impl<N: SecretStore, L: SecretStore> SecretStore for MigratingStore<N, L> {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError> {
        self.current.set(key, secret)
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError> {
        if let Some(found) = self.current.get(key)? {
            return Ok(Some(found));
        }
        let Some(old) = self.legacy.get(key)? else {
            return Ok(None);
        };
        // A failed copy is retried on the next read; the user still gets a working key now.
        let _ = self.current.set(key, old.expose());
        Ok(Some(old))
    }

    fn delete(&self, key: &str) -> Result<(), KeychainError> {
        // Legacy first: if it fails, the current copy is still there and nothing is resurrected.
        self.legacy.delete(key)?;
        self.current.delete(key)
    }
}
