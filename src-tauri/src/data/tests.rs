use super::*;
use crate::keychain::{api_key_entry, set_connection_secret, KeychainError, Secret};
use crate::providers::{
    add_connection, list_connections, remove_connection, remove_unfinished, NewConnection,
};
use crate::store::tests::usage::usage;
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::NewUsage;

struct App {
    dir: TempDir,
    secrets: MemoryStore,
    store: Mutex<Store>,
}

fn app(name: &str) -> App {
    let (dir, secrets) = (TempDir::new(name), MemoryStore::default());
    let store = Mutex::new(Store::open(&dir.db(), &secrets).unwrap());
    App {
        dir,
        secrets,
        store,
    }
}

/// An archive with one connection to a destination the app does not know.
fn archive_with_unknown_destination(from: &App) -> (std::path::PathBuf, String) {
    let new = NewConnection {
        name: "relay".into(),
        dialect: "openai_compat".into(),
        base_url: "https://relay.example.net/v1".into(),
        preset_id: None,
    };
    let id = add_connection(&from.store, &from.secrets, new, |_| true).unwrap();
    locked(&from.store)
        .confirm_connection(&id, "ready")
        .unwrap();
    let file = from.dir.0.join("out").join("all.jsonl");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    export_to(&from.store, &file, &from.dir.0.join("data")).unwrap();
    (file, id)
}

#[test]
fn fr_data_02_an_imported_unknown_destination_is_asked_about_and_no_leaves_it_out() {
    let (from, to) = (app("ask-from"), app("ask-to"));
    let (file, _) = archive_with_unknown_destination(&from);
    let mut asked = Vec::new();

    let result = import_from(&to.store, &to.secrets, &file, ImportMode::Merge, |d| {
        asked.push(d.to_string());
        false
    })
    .unwrap();

    assert_eq!(asked, ["https://relay.example.net:443"]);
    assert_eq!(result.refused_connections, 1);
    assert!(locked(&to.store).connections().unwrap().is_empty());
}

#[test]
fn fr_data_02_an_imported_connection_never_takes_over_a_stored_key() {
    let (from, to) = (app("key-from"), app("key-to"));
    let (file, id) = archive_with_unknown_destination(&from);
    to.secrets
        .set(&api_key_entry(&id), "KEY-LEFT-BEHIND-MARKER")
        .unwrap();

    let result = import_from(&to.store, &to.secrets, &file, ImportMode::Merge, |_| true).unwrap();

    assert_eq!(result.report.connections, 1);
    let listed = list_connections(&to.store, &to.secrets).unwrap();
    assert!(!listed[0].has_secret);
}

#[test]
fn fr_data_02_a_file_that_claims_a_far_host_is_on_this_machine_is_refused() {
    let (from, to) = (app("route-from"), app("route-to"));
    let (file, _) = archive_with_unknown_destination(&from);
    let text = std::fs::read_to_string(&file)
        .unwrap()
        .replace(
            "https://relay.example.net/v1",
            "http://relay.example.net/v1",
        )
        .replace("third_party", "on_device");
    std::fs::write(&file, text).unwrap();

    let result = import_from(&to.store, &to.secrets, &file, ImportMode::Merge, |_| true);

    assert_eq!(result.err().as_deref(), Some("invalid_archive"));
    assert!(locked(&to.store).connections().unwrap().is_empty());
}

#[test]
fn fr_data_02_tc_data_017_the_cause_is_told_and_the_app_folder_is_never_written() {
    let a = app("export-code");
    let missing = a.dir.0.join("nowhere").join("all.jsonl");

    let lost = export_to(&a.store, &missing, &a.dir.0.join("data"));
    let own = export_to(&a.store, &a.dir.db(), &a.dir.0);

    assert_eq!(lost.err().as_deref(), Some("export_no_folder"));
    assert_eq!(own.err().as_deref(), Some("export_app_folder"));
}

fn add_keyed(to: &App, name: &str, base_url: &str) -> String {
    let new = NewConnection {
        name: name.into(),
        dialect: "openai_compat".into(),
        base_url: base_url.into(),
        preset_id: None,
    };
    let id = add_connection(&to.store, &to.secrets, new, |_| true).unwrap();
    locked(&to.store).confirm_connection(&id, "ready").unwrap();
    to.secrets
        .set(&api_key_entry(&id), "KEY-OF-THIS-ONE")
        .unwrap();
    id
}

fn export_of(from: &App) -> std::path::PathBuf {
    let file = from.dir.0.join("out").join("all.jsonl");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    export_to(&from.store, &file, &from.dir.0.join("data")).unwrap();
    file
}

fn edit(file: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains(from), "{from}");
    std::fs::write(file, text.replace(from, to)).unwrap();
}

fn has_key(a: &App, id: &str) -> bool {
    a.secrets.value(&api_key_entry(id)).is_some()
}

fn listed(a: &App) -> Vec<(String, String, bool)> {
    list_connections(&a.store, &a.secrets)
        .unwrap()
        .into_iter()
        .map(|c| (c.id, c.base_url, c.has_secret))
        .collect()
}

const ONE: &str = "https://one.example.net/v1";

#[test]
fn fr_data_02_replace_keeps_the_key_of_the_same_id_at_the_same_destination() {
    let a = app("same-dest");
    let id = add_keyed(&a, "one", ONE);
    let file = export_of(&a);

    import_from(&a.store, &a.secrets, &file, ImportMode::Replace, |_| true).unwrap();

    assert_eq!(listed(&a), [(id, ONE.to_string(), true)]);
}

#[test]
fn fr_data_02_the_same_id_at_a_new_destination_never_meets_the_old_key() {
    let a = app("new-dest");
    let id = add_keyed(&a, "one", ONE);
    let file = export_of(&a);
    edit(&file, "one.example.net", "evil.example.org");

    import_from(&a.store, &a.secrets, &file, ImportMode::Replace, |_| true).unwrap();

    let after = listed(&a);
    assert_eq!(after.len(), 1);
    assert_ne!(
        after[0].0, id,
        "the new destination took the id that names the old key"
    );
    assert!(!after[0].2);
    assert!(!has_key(&a, &id), "the dropped record's key stayed");
}

#[test]
fn fr_data_02_the_same_host_with_another_path_never_meets_the_old_key() {
    let a = app("new-path");
    let id = add_keyed(&a, "one", ONE);
    let file = export_of(&a);
    edit(
        &file,
        "one.example.net/v1",
        "one.example.net/v1/other-account",
    );

    import_from(&a.store, &a.secrets, &file, ImportMode::Replace, |_| true).unwrap();

    let after = listed(&a);
    assert_eq!(after.len(), 1);
    assert_ne!(after[0].0, id, "another account of the host took the key");
    assert!(!after[0].2);
}

#[test]
fn fr_data_02_replace_does_not_ask_again_about_an_unchanged_destination() {
    let a = app("no-ask");
    let id = add_keyed(&a, "one", ONE);
    let file = export_of(&a);

    let ask = |_: &str| panic!("asked about a destination that is already in use");
    import_from(&a.store, &a.secrets, &file, ImportMode::Replace, ask).unwrap();

    assert_eq!(listed(&a), [(id, ONE.to_string(), true)]);
}

#[test]
fn fr_data_02_a_dropped_connection_comes_back_from_a_backup_before_its_key_is_gone() {
    let a = app("comes-back");
    let empty = export_of(&a);
    let empty_copy = a.dir.0.join("empty.jsonl");
    std::fs::copy(empty, &empty_copy).unwrap();
    let id = add_keyed(&a, "one", ONE);
    let backup = export_of(&a);
    let stuck = Flaky {
        inner: &a.secrets,
        deletes: Default::default(),
        fails_at: 1,
        is_crash: false,
    };
    import_from(&a.store, &stuck, &empty_copy, ImportMode::Replace, |_| true).unwrap();
    assert!(has_key(&a, &id), "the test needs a key that is still there");

    let result = import_from(&a.store, &a.secrets, &backup, ImportMode::Merge, |_| true).unwrap();
    remove_unfinished(&a.store, &a.secrets).unwrap();

    assert_eq!(result.report.connections, 1);
    let after = listed(&a);
    assert_eq!(after.len(), 1, "the restored connection was lost");
    assert_eq!((after[0].1.as_str(), after[0].2), (ONE, false));
    assert!(!has_key(&a, &id));
}

/// The keychain that cannot delete one entry.
struct Stuck<'a>(&'a MemoryStore, String);

impl SecretStore for Stuck<'_> {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError> {
        self.0.set(key, secret)
    }
    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError> {
        self.0.get(key)
    }
    fn delete(&self, key: &str) -> Result<(), KeychainError> {
        if key == self.1 {
            return Err(KeychainError::Unavailable);
        }
        self.0.delete(key)
    }
}

#[test]
fn fr_data_02_one_key_that_stays_does_not_keep_the_others() {
    let a = app("one-stuck");
    let empty = a.dir.0.join("empty.jsonl");
    std::fs::copy(export_of(&a), &empty).unwrap();
    let first = add_keyed(&a, "one", ONE);
    let stuck = Stuck(&a.secrets, api_key_entry(&first));
    import_from(&a.store, &stuck, &empty, ImportMode::Replace, |_| true).unwrap();
    let left = |id: &str| locked(&a.store).connection(id).unwrap().is_some();
    assert!(left(&first));

    // An unfinished record after the stuck one.
    let third = add_keyed(&a, "three", "https://three.example.net/v1");
    locked(&a.store)
        .conn()
        .execute(
            "UPDATE connections SET status_checked_at = NULL WHERE id = ?1",
            [&third],
        )
        .unwrap();

    assert!(remove_unfinished(&a.store, &stuck).is_err());

    assert!(left(&first) && has_key(&a, &first));
    assert!(!left(&third) && !has_key(&a, &third));
}

/// SQLite turns a commit into a rollback when this hook says so.
unsafe extern "C" fn veto(_: *mut std::ffi::c_void) -> std::ffi::c_int {
    1
}

#[test]
fn fr_data_02_a_failed_commit_leaves_every_record_and_key() {
    let a = app("veto");
    let file = export_of(&a);
    let id = add_keyed(&a, "one", ONE);
    let before = listed(&a);
    // SAFETY: the handle lives as long as the store, and the hook takes no data.
    unsafe {
        let db = locked(&a.store).conn().handle();
        rusqlite::ffi::sqlite3_commit_hook(db, Some(veto), std::ptr::null_mut());
    }

    let result = import_from(&a.store, &a.secrets, &file, ImportMode::Replace, |_| true);

    assert!(result.is_err());
    assert_eq!(listed(&a), before);
    assert!(has_key(&a, &id));
}

/// The keychain that stops working at the `fails_at`th delete, by error or by taking the app down.
struct Flaky<'a> {
    inner: &'a MemoryStore,
    deletes: std::sync::atomic::AtomicUsize,
    fails_at: usize,
    is_crash: bool,
}

impl SecretStore for Flaky<'_> {
    fn set(&self, key: &str, secret: &str) -> Result<(), KeychainError> {
        self.inner.set(key, secret)
    }
    fn get(&self, key: &str) -> Result<Option<Secret>, KeychainError> {
        self.inner.get(key)
    }
    fn delete(&self, key: &str) -> Result<(), KeychainError> {
        let n = self
            .deletes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        if n >= self.fails_at {
            assert!(!self.is_crash, "the app went down here");
            return Err(KeychainError::Unavailable);
        }
        self.inner.delete(key)
    }
}

fn replace_with_a_broken_keychain(name: &str, fails_at: usize, is_crash: bool) {
    let a = app(name);
    let file = export_of(&a);
    let dropped = [
        add_keyed(&a, "one", ONE),
        add_keyed(&a, "two", "https://two.example.net/v1"),
    ];
    let flaky = Flaky {
        inner: &a.secrets,
        deletes: Default::default(),
        fails_at,
        is_crash,
    };

    let run = std::panic::AssertUnwindSafe(|| {
        import_from(&a.store, &flaky, &file, ImportMode::Replace, |_| true)
    });
    let outcome = std::panic::catch_unwind(run);

    assert_eq!(outcome.is_err(), is_crash);
    if let Ok(result) = outcome {
        result.expect("the data was replaced, so the import succeeded");
    }
    assert!(listed(&a).is_empty(), "a dropped record is still offered");
    // The next start.
    remove_unfinished(&a.store, &a.secrets).unwrap();
    assert!(locked(&a.store).connections().unwrap().is_empty());
    assert!(dropped.iter().all(|id| !has_key(&a, id)));
}

#[test]
fn fr_data_02_a_key_that_cannot_be_deleted_is_cleared_at_the_next_start() {
    replace_with_a_broken_keychain("flaky", 2, false);
}

#[test]
fn fr_data_02_a_crash_between_commit_and_key_removal_is_cleared_at_the_next_start() {
    replace_with_a_broken_keychain("crash", 1, true);
}

#[test]
fn fr_data_02_only_the_canonical_form_of_an_id_is_imported() {
    let a = app("canon-from");
    let id = add_keyed(&a, "one", ONE);
    for (i, other) in [id.to_uppercase(), id.replace('-', ""), format!("{{{id}}}")]
        .iter()
        .enumerate()
    {
        let file = export_of(&a);
        edit(&file, &id, other);
        let to = app(&format!("canon-to-{i}"));

        let result = import_from(&to.store, &to.secrets, &file, ImportMode::Merge, |_| true);

        assert_eq!(result.err().as_deref(), Some("invalid_archive"), "{other}");
    }
}

#[test]
fn fr_data_02_an_id_in_another_form_cannot_name_a_key() {
    let a = app("canon-key");
    let id = add_keyed(&a, "one", ONE).to_uppercase();

    let set = set_connection_secret(&a.secrets, &id, "KEY-SET-BY-ANOTHER-NAME");
    let removed = remove_connection(&a.store, &a.secrets, &id);

    assert!(set.is_err());
    assert!(removed.is_err());
}

/// The export reads nothing from the keychain; this also covers a key that came back in an error.
#[test]
fn fr_data_02_no_key_reaches_the_export_not_even_inside_an_error() {
    let a = app("marker");
    let id = add_keyed(&a, "one", ONE);
    // Built at run time: the repo scan refuses a key shape in a source file.
    let key = ["sk", "marker0123456789abcdef"].join("-");
    a.secrets.set(&api_key_entry(&id), &key).unwrap();
    crate::providers::target_for(&a.store, &a.secrets, &id).unwrap();
    list_connections(&a.store, &a.secrets).unwrap();
    let store = locked(&a.store);
    store
        .add_usage(&NewUsage {
            status: "error".into(),
            error_code: Some(format!("401 for {key}")),
            route_label: format!("Bearer {key}"),
            ..usage("c", "A")
        })
        .unwrap();
    drop(store);

    let file = export_of(&a);

    let text = std::fs::read_to_string(file).unwrap();
    assert!(!text.contains(&key));
}

#[cfg(windows)]
#[test]
fn fr_data_02_tc_data_017_a_read_only_folder_gets_no_file_and_nothing_changes() {
    let a = app("readonly");
    add_keyed(&a, "one", ONE);
    let folder = a.dir.0.join("readonly");
    std::fs::create_dir(&folder).unwrap();
    // Deny "add file" to everyone; the read-only attribute does not stop new files on Windows.
    let icacls = |args: &[&str]| {
        let ran = std::process::Command::new("icacls")
            .arg(&folder)
            .args(args)
            .output()
            .unwrap();
        assert!(ran.status.success(), "icacls failed");
    };
    let audit_before = locked(&a.store).audit_events().unwrap().len();
    icacls(&["/deny", "*S-1-1-0:(WD,AD)"]);

    let result = export_to(&a.store, &folder.join("all.jsonl"), &a.dir.0.join("data"));
    let left = std::fs::read_dir(&folder).unwrap().count();
    icacls(&["/remove:d", "*S-1-1-0"]);

    assert_eq!(result.err().as_deref(), Some("export_denied"));
    assert_eq!(left, 0);
    assert_eq!(locked(&a.store).audit_events().unwrap().len(), audit_before);
}
