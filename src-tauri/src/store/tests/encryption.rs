use super::*;
use crate::keychain::OsKeychain;

const MARKER: &str = "PLAINTEXT-MARKER-รายงานลับ-7731";

fn store_with_marker(dir: &TempDir, secrets: &MemoryStore) -> Store {
    let store = Store::open(&dir.db(), secrets).unwrap();
    let conv = new_conversation(&store, MARKER);
    store
        .append_message(&user_says(&conv, &text_json(MARKER)))
        .unwrap();
    store
}

#[test]
fn nfr_sec_03_tc_data_001_files_on_disk_hold_no_readable_conversation_text() {
    let dir = TempDir::new("plaintext");
    let secrets = MemoryStore::default();
    let store = store_with_marker(&dir, &secrets);

    let while_open = dir.all_bytes();
    drop(store);
    let after_close = dir.all_bytes();

    assert!(!while_open.is_empty() && !after_close.is_empty());
    assert!(
        !contains(&while_open, MARKER.as_bytes()),
        "marker in db/WAL while open"
    );
    assert!(
        !contains(&after_close, MARKER.as_bytes()),
        "marker in db after close"
    );
}

#[test]
fn nfr_sec_03_tc_data_001_database_cannot_be_read_without_the_key() {
    let dir = TempDir::new("nokey");
    drop(store_with_marker(&dir, &MemoryStore::default()));

    let no_key = read_schema_with(&dir.db(), None);
    let wrong_key = read_schema_with(&dir.db(), Some(&"ab".repeat(32)));

    assert!(no_key.is_err());
    assert!(wrong_key.is_err());
}

#[test]
fn nfr_sec_03_tc_data_001_the_keychain_key_reads_the_database() {
    let dir = TempDir::new("withkey");
    let secrets = MemoryStore::default();
    drop(store_with_marker(&dir, &secrets));

    let key = secrets.value(DB_KEY).unwrap();

    assert!(read_schema_with(&dir.db(), Some(&key)).unwrap() > 0);
}

#[test]
fn nfr_sec_03_key_is_256_random_bits_created_once_and_never_written_to_disk() {
    let dir = TempDir::new("keyonce");
    let secrets = MemoryStore::default();
    drop(store_with_marker(&dir, &secrets));
    let first = secrets.value(DB_KEY).unwrap();

    drop(Store::open(&dir.db(), &secrets).unwrap());

    assert_eq!(first.len(), 64);
    assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(secrets.value(DB_KEY).unwrap(), first);
    assert!(!contains(&dir.all_bytes(), first.as_bytes()));
}

#[test]
fn nfr_sec_03_each_install_gets_its_own_key() {
    let (a, b) = (TempDir::new("keya"), TempDir::new("keyb"));
    let (sa, sb) = (MemoryStore::default(), MemoryStore::default());

    drop(Store::open(&a.db(), &sa).unwrap());
    drop(Store::open(&b.db(), &sb).unwrap());

    assert_ne!(sa.value(DB_KEY), sb.value(DB_KEY));
}

#[test]
fn nfr_sec_03_existing_database_without_its_key_is_refused_not_replaced() {
    let dir = TempDir::new("lostkey");
    drop(store_with_marker(&dir, &MemoryStore::default()));
    let empty_keychain = MemoryStore::default();

    let result = Store::open(&dir.db(), &empty_keychain);

    assert_eq!(result.err(), Some(StoreError::KeyMissing));
    assert_eq!(empty_keychain.value(DB_KEY), None);
}

#[test]
fn nfr_sec_03_tc_nfr_061_reopen_returns_all_100_conversations_readable() {
    let dir = TempDir::new("hundred");
    let secrets = MemoryStore::default();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    let ids: Vec<String> = (1..=100)
        .map(|i| {
            let conv = new_conversation(&store, &format!("แชต {i}"));
            let body = text_json(&format!("{MARKER} #{i}"));
            store.append_message(&user_says(&conv, &body)).unwrap();
            conv
        })
        .collect();
    drop(store);

    let store = Store::open(&dir.db(), &secrets).unwrap();

    assert_eq!(store.conversation_count().unwrap(), 100);
    assert_eq!(
        store.raw_log(&ids[0]).unwrap()[0].content_json,
        text_json(&format!("{MARKER} #1"))
    );
    assert_eq!(
        store.raw_log(&ids[99]).unwrap()[0].content_json,
        text_json(&format!("{MARKER} #100"))
    );
    drop(store);
    assert!(!contains(&dir.all_bytes(), MARKER.as_bytes()));
}

#[test]
fn nfr_sec_03_tc_nfr_023_rotated_key_opens_old_data_and_the_old_key_no_longer_does() {
    let dir = TempDir::new("rotate");
    let secrets = MemoryStore::default();
    let store = store_with_marker(&dir, &secrets);
    let old_key = secrets.value(DB_KEY).unwrap();

    store.rotate_key(&secrets).unwrap();
    drop(store);
    let store = Store::open(&dir.db(), &secrets).unwrap();

    assert_ne!(secrets.value(DB_KEY).unwrap(), old_key);
    assert_eq!(store.conversation_count().unwrap(), 1);
    assert!(read_schema_with(&dir.db(), Some(&old_key)).is_err());
    assert_eq!(secrets.value("db/master-key.next"), None);
}

#[test]
fn nfr_sec_03_tc_nfr_023_rotation_cut_off_before_saving_the_new_key_still_opens() {
    let dir = TempDir::new("rotatecrash");
    let secrets = MemoryStore::default();
    let store = store_with_marker(&dir, &secrets);
    let next = "cd".repeat(32);
    secrets.set("db/master-key.next", &next).unwrap();
    store
        .conn
        .execute_batch(&format!("PRAGMA rekey = \"x'{next}'\";"))
        .unwrap();
    drop(store);

    let store = Store::open(&dir.db(), &secrets).unwrap();

    assert_eq!(store.conversation_count().unwrap(), 1);
    assert_eq!(secrets.value(DB_KEY).unwrap(), next);
}

#[test]
fn nfr_rel_01_database_runs_in_wal_mode_with_full_sync_and_foreign_keys() {
    let dir = TempDir::new("pragmas");
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    let pragma = |name: &str| -> String {
        store
            .conn
            .query_row(&format!("PRAGMA {name}"), [], |r| {
                r.get::<_, rusqlite::types::Value>(0)
            })
            .map(|v| format!("{v:?}"))
            .unwrap()
    };

    assert_eq!(pragma("journal_mode"), "Text(\"wal\")");
    assert_eq!(pragma("synchronous"), "Integer(2)");
    assert_eq!(pragma("foreign_keys"), "Integer(1)");
    assert!(!pragma("cipher_version").is_empty());
}

// Real OS keychain end to end; same Linux rule as the row 2 keychain tests.
#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "needs a Secret Service daemon: CI runs these with --ignored under dbus-run-session"
)]
fn nfr_sec_03_keychain_store_db_key_lives_in_the_os_keychain() {
    let dir = TempDir::new("oskeychain");
    let service = format!("lite-code-test-dbkey-{}", std::process::id());
    let keychain = OsKeychain::new(&service);

    drop(Store::open(&dir.db(), &keychain).unwrap());
    let reopened = Store::open(&dir.db(), &keychain);
    let saved = keychain.get(DB_KEY).unwrap().map(|s| s.expose().len());
    keychain.delete(DB_KEY).unwrap();

    assert!(reopened.is_ok());
    assert_eq!(saved, Some(64));
}

const RACERS: usize = 6;

/// `RACERS` threads open one fresh path at the same instant; returns each result and a reopen.
fn race_first_open() -> Vec<std::result::Result<(), StoreError>> {
    let dir = TempDir::new("race");
    let secrets = Arc::new(MemoryStore::default());
    let start = Arc::new(std::sync::Barrier::new(RACERS));
    let handles: Vec<_> = (0..RACERS)
        .map(|_| {
            let (path, secrets, start) = (dir.db(), secrets.clone(), start.clone());
            std::thread::spawn(move || {
                start.wait();
                Store::open(&path, &*secrets).map(drop)
            })
        })
        .collect();
    let mut results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    results.push(Store::open(&dir.db(), &*secrets).map(drop));
    results
}

#[test]
fn nfr_sec_03_first_time_opens_of_one_path_at_the_same_moment_all_succeed() {
    let rounds: Vec<_> = (0..3).flat_map(|_| race_first_open()).collect();

    assert_eq!(rounds, vec![Ok(()); 3 * (RACERS + 1)]);
}

#[test]
fn nfr_sec_03_sqlcipher_settings_are_pinned_to_version_4() {
    let dir = TempDir::new("cipherpin");
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    let setting = |name: &str| -> String {
        store
            .conn
            .query_row(&format!("PRAGMA {name}"), [], |r| {
                r.get::<_, rusqlite::types::Value>(0)
            })
            .map(|v| match v {
                rusqlite::types::Value::Integer(i) => i.to_string(),
                rusqlite::types::Value::Text(t) => t,
                other => format!("{other:?}"),
            })
            .unwrap()
    };

    let settings = [
        "cipher_page_size",
        "kdf_iter",
        "cipher_hmac_algorithm",
        "cipher_kdf_algorithm",
        "cipher_plaintext_header_size",
    ]
    .map(setting);

    assert_eq!(
        settings,
        ["4096", "256000", "HMAC_SHA512", "PBKDF2_HMAC_SHA512", "0"].map(String::from)
    );
}

#[test]
fn nfr_sec_03_empty_or_foreign_file_is_refused_and_left_untouched() {
    let (empty, garbage) = (TempDir::new("emptyfile"), TempDir::new("garbagefile"));
    std::fs::write(empty.db(), b"").unwrap();
    std::fs::write(garbage.db(), vec![7u8; 8192]).unwrap();
    let with_key = MemoryStore::default();
    with_key.set(DB_KEY, &"ab".repeat(32)).unwrap();

    let no_key = Store::open(&empty.db(), &MemoryStore::default()).err();
    let foreign = Store::open(&garbage.db(), &with_key).err();

    assert_eq!(no_key, Some(StoreError::KeyMissing));
    assert_eq!(foreign, Some(StoreError::KeyMismatch));
    assert_eq!(std::fs::read(garbage.db()).unwrap(), vec![7u8; 8192]);
}

// One handle per database: a rotation through one handle locks out a second handle opened before it.
#[test]
fn nfr_sec_03_second_handle_open_during_rotation_fails_closed_not_open() {
    let dir = TempDir::new("twohandles");
    let secrets = MemoryStore::default();
    let first = store_with_marker(&dir, &secrets);
    let second = Store::open(&dir.db(), &secrets).unwrap();

    first.rotate_key(&secrets).unwrap();

    assert_eq!(second.conversation_count(), Err(StoreError::KeyMismatch));
}

#[test]
fn nfr_sec_03_errors_keep_their_cause_but_no_path_or_text() {
    let io = std::io::Error::new(std::io::ErrorKind::NotFound, r"C:\Users\someone\secret.db");
    let sqlite = rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR_WRITE),
        Some(r"disk I/O error at C:\Users\someone".into()),
    );

    let (io, sqlite) = (StoreError::from(io), StoreError::from(sqlite));
    let shown = format!("{io:?} {io} {sqlite:?} {sqlite}");

    assert!(
        shown.contains("NotFound") && shown.contains("778"),
        "{shown}"
    );
    assert!(!shown.contains("someone"), "{shown}");
    assert_eq!((io.code(), sqlite.code()), ("db_io_failed", "db_failed"));
}

/// A database made on 2026-12-24 by rusqlite 0.40 (SQLite 3.51) under a key that exists only here:
/// a newer SQLCipher must still open what people already have.
const EARLIER_DATABASE: &[u8] = include_bytes!("fixtures/rusqlite-0.40.db.bin");

fn earlier_key() -> MemoryStore {
    let secrets = MemoryStore::default();
    secrets.set(DB_KEY, &"0f".repeat(32)).unwrap();
    secrets
}

#[test]
fn nfr_sec_03_a_database_from_an_earlier_release_still_opens() {
    let dir = TempDir::new("earlier");
    std::fs::write(dir.db(), EARLIER_DATABASE).unwrap();

    let store = Store::open(&dir.db(), &earlier_key()).unwrap();

    let read = |sql: &str| store.conn().query_row(sql, [], |r| r.get::<_, String>(0));
    assert_eq!(read("SELECT title FROM conversations").unwrap(), MARKER);
    assert_eq!(read("PRAGMA integrity_check").unwrap(), "ok");
}

// Two data folders under one keychain service: the app and its verify run (test/e2e/verify.mjs).
#[test]
fn nfr_sec_03_a_second_data_folder_reuses_the_key_and_never_locks_the_first_out() {
    let (first, second, secrets) = (
        TempDir::new("first"),
        TempDir::new("second"),
        MemoryStore::default(),
    );
    drop(Store::open(&first.db(), &secrets).unwrap());
    let key = secrets.value(DB_KEY);

    drop(Store::open(&second.db(), &secrets).unwrap());

    assert_eq!(secrets.value(DB_KEY), key);
    Store::open(&first.db(), &secrets).unwrap();
}
