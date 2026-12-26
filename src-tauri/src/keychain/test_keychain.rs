//! The real OS keychain for a test: what is written through it is removed again, also when the
//! test fails.
use super::{KeychainError, OsKeychain, Secret, SecretStore};
use std::sync::Mutex;

pub(crate) struct TestKeychain {
    os: OsKeychain,
    written: Mutex<Vec<String>>,
}

impl TestKeychain {
    pub(crate) fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let service = format!("lite-code-test-{name}-{}-{nanos}", std::process::id());
        Self {
            os: OsKeychain::new(&service),
            written: Mutex::default(),
        }
    }

    pub(crate) fn service(&self) -> &str {
        &self.os.service
    }
}

impl SecretStore for TestKeychain {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError> {
        // Noted first: a write that fails halfway may still have left an entry.
        let mut written = self.written.lock().unwrap_or_else(|e| e.into_inner());
        written.push(key.to_string());
        self.os.set(key, secret)
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError> {
        self.os.get(key)
    }

    fn delete(&self, key: &str) -> Result<(), KeychainError> {
        self.os.delete(key)
    }
}

impl Drop for TestKeychain {
    fn drop(&mut self) {
        let written = self.written.get_mut().unwrap_or_else(|e| e.into_inner());
        for key in written {
            let _ = self.os.delete(key);
        }
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn d11_a_test_keychain_removes_what_it_made_also_when_the_test_fails() {
    let mut service = String::new();

    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let keychain = TestKeychain::new("guard");
        service = keychain.service().to_string();
        keychain.set("audit/chain-key", "made-by-a-test").unwrap();
        keychain.set("db/master-key", "made-by-a-test").unwrap();
        panic!("as a failing assert would");
    }));

    assert!(failed.is_err());
    let after = OsKeychain::new(&service);
    assert!(after.get("audit/chain-key").unwrap().is_none());
    assert!(after.get("db/master-key").unwrap().is_none());
}
