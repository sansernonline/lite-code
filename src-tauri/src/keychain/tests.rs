use super::*;
use std::collections::HashMap;
use std::sync::Mutex;

const KEY: &str = "conn/0198a000-0000-7000-8000-0000000000c1/api-key";
// Split so the repo scan (TC-NFR-006) finds no key-shaped literal.
const SECRET: &str = concat!("sk-", "FAKE-TESTKEY-1234567890");

#[derive(Default)]
struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError> {
        self.0.lock().unwrap().insert(key.into(), secret.into());
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .get(key)
            .map(|s| Secret::new(s.clone())))
    }
    fn delete(&self, key: &str) -> Result<(), KeychainError> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

struct TestStore(OsKeychain);

impl TestStore {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(OsKeychain::new(&format!(
            "lite-code-test-{name}-{}-{nanos}",
            std::process::id()
        )))
    }
}

impl std::ops::Deref for TestStore {
    type Target = OsKeychain;
    fn deref(&self) -> &OsKeychain {
        &self.0
    }
}

impl Drop for TestStore {
    fn drop(&mut self) {
        let _ = self.0.delete(KEY);
    }
}

const ID: &str = "0198a000-0000-7000-8000-0000000000c1";

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn nfr_sec_01_tc_nfr_006_set_then_get_returns_the_secret_from_the_os_keychain() {
    let s = TestStore::new("roundtrip");

    s.set(KEY, SECRET).unwrap();

    assert_eq!(s.get(KEY).unwrap().unwrap().expose(), SECRET);
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn nfr_sec_01_tc_nfr_059_secret_persists_for_a_new_handle_to_the_same_service() {
    let s = TestStore::new("persist");
    s.set(KEY, SECRET).unwrap();

    let reopened = OsKeychain::new(&s.service);

    assert_eq!(reopened.get(KEY).unwrap().unwrap().expose(), SECRET);
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn nfr_sec_01_tc_nfr_059_set_again_replaces_the_old_secret() {
    let s = TestStore::new("replace");
    s.set(KEY, "first-secret-value").unwrap();

    s.set(KEY, SECRET).unwrap();

    assert_eq!(s.get(KEY).unwrap().unwrap().expose(), SECRET);
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn nfr_sec_01_tc_nfr_006_delete_removes_the_secret() {
    let s = TestStore::new("delete");
    s.set(KEY, SECRET).unwrap();

    s.delete(KEY).unwrap();

    assert!(s.get(KEY).unwrap().is_none());
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn nfr_sec_01_tc_nfr_006_get_and_delete_of_a_missing_key_are_not_errors() {
    let s = TestStore::new("missing");

    assert!(s.get(KEY).unwrap().is_none());
    assert!(s.delete(KEY).is_ok());
}

#[test]
fn nfr_sec_02_tc_nfr_007_secret_debug_never_shows_the_value() {
    let secret = Secret::new(SECRET.into());

    assert!(!format!("{secret:?}").contains("TESTKEY"));
}

#[test]
fn nfr_sec_02_tc_nfr_007_errors_carry_no_secret_text() {
    let leaky =
        || -> Box<dyn std::error::Error + Send + Sync> { format!("denied {SECRET}").into() };
    let os_errors = [
        keyring::Error::BadEncoding(SECRET.as_bytes().to_vec()),
        keyring::Error::BadDataFormat(SECRET.as_bytes().to_vec(), leaky()),
        keyring::Error::PlatformFailure(leaky()),
        keyring::Error::NoStorageAccess(leaky()),
        keyring::Error::Invalid("secret".into(), SECRET.into()),
    ];

    for os_error in os_errors {
        let e = os::classify(os_error);
        let shown = format!("{e} {e:?} {}", serde_json::to_string(&e).unwrap());
        assert!(!shown.contains("TESTKEY"), "{shown}");
    }
}

#[test]
fn nfr_sec_02_tc_nfr_060_hint_shows_ellipsis_and_last_4() {
    assert_eq!(secret_hint(SECRET), "…7890");
}

#[test]
fn nfr_sec_02_tc_nfr_060_hint_hides_a_short_secret() {
    assert_eq!(secret_hint("short"), "[redacted]");
}

#[test]
fn nfr_sec_01_set_connection_secret_stores_under_the_conn_key_and_returns_only_a_hint() {
    let store = MemoryStore::default();

    let result = set_connection_secret(&store, ID, &format!("  {SECRET}\n")).unwrap();

    assert_eq!(store.get(KEY).unwrap().unwrap().expose(), SECRET);
    assert_eq!(
        serde_json::to_string(&result).unwrap(),
        r#"{"hasSecret":true,"secretHint":"…7890"}"#
    );
}

#[test]
fn nfr_sec_01_set_connection_secret_rejects_a_connection_id_that_could_escape_the_key_path() {
    let store = MemoryStore::default();

    assert_eq!(
        set_connection_secret(&store, "../db/master-key", SECRET).unwrap_err(),
        KeychainError::InvalidKey
    );
}

#[test]
fn nfr_sec_01_set_connection_secret_rejects_empty_and_oversized_secrets() {
    let store = MemoryStore::default();

    assert_eq!(
        set_connection_secret(&store, ID, "  ").unwrap_err(),
        KeychainError::InvalidSecret
    );
    assert_eq!(
        set_connection_secret(&store, ID, &"x".repeat(MAX_SECRET_CHARS + 1)).unwrap_err(),
        KeychainError::InvalidSecret
    );
}

#[test]
fn nfr_sec_02_tc_nfr_007_serialized_error_is_a_code_without_the_secret() {
    let store = MemoryStore::default();

    let err = set_connection_secret(&store, "bad id", SECRET).unwrap_err();

    assert_eq!(serde_json::to_string(&err).unwrap(), r#""invalid_key""#);
}

#[test]
fn nfr_sec_01_tc_nfr_006_rejects_a_secret_over_the_os_blob_limit_as_invalid_secret() {
    let store = MemoryStore::default();

    let result = set_connection_secret(&store, ID, &"😀".repeat(MAX_SECRET_CHARS));

    assert_eq!(result.unwrap_err(), KeychainError::InvalidSecret);
}

#[test]
fn nfr_sec_02_tc_nfr_060_hint_counts_code_points_like_mask_ts() {
    assert_eq!(secret_hint("abcdefghijk😀😀"), "…jk😀😀");
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn nfr_sec_01_tc_nfr_006_os_keychain_stores_a_non_bmp_secret_at_the_size_limit() {
    let s = TestStore::new("nonbmp");
    let secret = "😀".repeat(MAX_SECRET_UTF16_UNITS / 2);

    set_connection_secret(&*s, ID, &secret).unwrap();

    assert_eq!(s.get(KEY).unwrap().unwrap().expose(), secret);
}

// ---- Migration from the old product name (agent-desk → lite-code, 2026-12-14) ----

fn migrating() -> MigratingStore<MemoryStore, MemoryStore> {
    MigratingStore::new(MemoryStore::default(), MemoryStore::default())
}

#[test]
fn nfr_sec_01_migrate_reads_a_secret_saved_under_the_old_name_and_copies_it() {
    let s = migrating();
    s.legacy_for_test().set(KEY, SECRET).unwrap();

    assert_eq!(s.get(KEY).unwrap().unwrap().expose(), SECRET);
    assert_eq!(
        s.current_for_test().get(KEY).unwrap().unwrap().expose(),
        SECRET
    );
}

#[test]
fn nfr_sec_01_migrate_keeps_the_old_copy_after_reading() {
    let s = migrating();
    s.legacy_for_test().set(KEY, SECRET).unwrap();

    s.get(KEY).unwrap();

    assert_eq!(
        s.legacy_for_test().get(KEY).unwrap().unwrap().expose(),
        SECRET
    );
}

#[test]
fn nfr_sec_01_migrate_prefers_the_new_name_when_both_exist() {
    let s = migrating();
    s.legacy_for_test().set(KEY, "old-value-xxxxxxxx").unwrap();
    s.set(KEY, SECRET).unwrap();

    assert_eq!(s.get(KEY).unwrap().unwrap().expose(), SECRET);
}

#[test]
fn nfr_sec_01_migrate_delete_removes_both_so_a_deleted_key_does_not_come_back() {
    let s = migrating();
    s.legacy_for_test().set(KEY, SECRET).unwrap();
    s.get(KEY).unwrap();

    s.delete(KEY).unwrap();

    assert!(s.get(KEY).unwrap().is_none());
    assert!(s.legacy_for_test().get(KEY).unwrap().is_none());
}

#[test]
fn nfr_sec_01_migrate_missing_everywhere_returns_none() {
    assert!(migrating().get(KEY).unwrap().is_none());
}

/// A store whose writes or deletes fail, to check the migration under partial failure.
#[derive(Default)]
struct FailingStore {
    inner: MemoryStore,
    fail_set: bool,
    fail_delete: bool,
}

impl SecretStore for FailingStore {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError> {
        if self.fail_set {
            return Err(KeychainError::Failed);
        }
        self.inner.set(key, secret)
    }
    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError> {
        self.inner.get(key)
    }
    fn delete(&self, key: &str) -> Result<(), KeychainError> {
        if self.fail_delete {
            return Err(KeychainError::Failed);
        }
        self.inner.delete(key)
    }
}

#[test]
fn nfr_sec_01_migrate_returns_the_old_secret_even_if_copying_fails() {
    let current = FailingStore {
        fail_set: true,
        ..Default::default()
    };
    let s = MigratingStore::new(current, MemoryStore::default());
    s.legacy_for_test().set(KEY, SECRET).unwrap();

    assert_eq!(s.get(KEY).unwrap().unwrap().expose(), SECRET);
}

#[test]
fn nfr_sec_01_migrate_failed_legacy_delete_keeps_the_current_copy() {
    let legacy = FailingStore {
        fail_delete: true,
        ..Default::default()
    };
    let s = MigratingStore::new(MemoryStore::default(), legacy);
    s.legacy_for_test().inner.set(KEY, SECRET).unwrap();
    s.get(KEY).unwrap();

    assert!(s.delete(KEY).is_err());
    assert_eq!(
        s.current_for_test().get(KEY).unwrap().unwrap().expose(),
        SECRET
    );
}
