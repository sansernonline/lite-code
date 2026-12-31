use super::KEY;
use crate::keychain::{set_connection_secret, SecretStore};
use crate::providers::*;
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::{ModelPrice, Store};
use serde_json::json;
use std::sync::Mutex;

struct App {
    store: Mutex<Store>,
    secrets: MemoryStore,
    dir: TempDir,
}

fn app() -> App {
    let dir = TempDir::new("providers");
    let secrets = MemoryStore::default();
    let store = Mutex::new(Store::open(&dir.db(), &secrets).unwrap());
    App {
        store,
        secrets,
        dir,
    }
}

fn new(name: &str, dialect: &str, base_url: &str, preset_id: Option<&str>) -> NewConnection {
    NewConnection {
        name: name.into(),
        dialect: dialect.into(),
        base_url: base_url.into(),
        preset_id: preset_id.map(Into::into),
    }
}

impl App {
    /// Adds with a user who says yes to whatever the dialog asks.
    fn add(&self, new: NewConnection) -> Result<String, String> {
        add_connection(&self.store, &self.secrets, new, |_| true)
    }

    /// Adds with this answer and returns what was asked.
    fn add_answering(
        &self,
        url: &str,
        preset: Option<&str>,
        yes: bool,
    ) -> (Result<String, String>, Vec<String>) {
        let mut asked = Vec::new();
        let new = new(url, "openai_compat", url, preset);
        let added = add_connection(&self.store, &self.secrets, new, |destination| {
            // The dialog waits for a person: nothing may be held meanwhile.
            assert!(
                self.store.try_lock().is_ok(),
                "the store is locked while asking"
            );
            asked.push(destination.to_string());
            yes
        });
        (added, asked)
    }

    fn rows(&self) -> usize {
        self.store.lock().unwrap().connections().unwrap().len()
    }

    fn add_with_key(&self, name: &str) -> String {
        let new = new(name, "openai_compat", "https://api.example.com/v1", None);
        let id = self.add(new).unwrap();
        set_connection_secret(&self.secrets, &id, KEY).unwrap();
        id
    }

    fn key_of(&self, id: &str) -> Option<String> {
        self.secrets.value(&format!("conn/{id}/api-key"))
    }

    fn list(&self) -> Vec<ConnectionSummary> {
        list_connections(&self.store, &self.secrets).unwrap()
    }
}

#[test]
fn fr_conn_01_add_confirm_list_and_remove() {
    let app = app();
    let id = app.add_with_key("Main");
    assert!(app.list().is_empty(), "not listed before the test passed");

    confirm_connection(&app.store, &id, "ready").unwrap();

    let listed = serde_json::to_string(&app.list()).unwrap();
    assert!(!listed.contains(KEY), "{listed}");
    let one = &app.list()[0];
    assert_eq!(
        (one.id.as_str(), one.status.as_str()),
        (id.as_str(), "ready")
    );
    assert_eq!(one.data_route, "third_party");
    assert!(!listed.contains("modelPrices"), "{listed}");
    assert_eq!(one.secret_hint.as_deref(), Some("…6789"));

    remove_connection(&app.store, &app.secrets, &id).unwrap();
    assert!(app.list().is_empty());
    assert_eq!(app.key_of(&id), None);
    remove_connection(&app.store, &app.secrets, &id).unwrap();
}

#[test]
fn fr_mdl_03_the_list_carries_the_prices_the_user_set() {
    let app = app();
    let id = app.add_with_key("Main");
    confirm_connection(&app.store, &id, "ready").unwrap();
    let price: ModelPrice =
        serde_json::from_value(json!({ "inMicros": 1_500_000, "outMicros": 0 })).unwrap();
    app.store
        .lock()
        .unwrap()
        .set_model_price(&id, "vendor/m", Some(&price))
        .unwrap();

    let listed = serde_json::to_value(app.list()).unwrap();

    let expected = json!([{ "model": "vendor/m", "inMicros": 1_500_000, "outMicros": 0 }]);
    assert_eq!(listed[0]["modelPrices"], expected);
}

#[test]
fn nfr_sec_01_add_refuses_what_the_screen_would_refuse() {
    let app = app();
    for url in [
        "http://example.com",
        "http://localhost:11434/v1",
        "https://user:pass@example.com",
        "https://example.com/v1?key=1",
        "https://example.com/#x",
        "ftp://example.com",
        "not a url",
    ] {
        let refused = app.add(new("n", "openai_compat", url, None));
        assert_eq!(refused, Err("invalid_base_url".into()), "{url}");
    }
    let local = "http://example.com";
    let preset_off_machine = new("n", "openai_compat", local, Some("ollama"));
    assert!(app.add(preset_off_machine).is_err());
    let url = "https://api.example.com";
    for (new, code) in [
        (new("  ", "openai_compat", url, None), "invalid_name"),
        (new("n", "nope", url, None), "invalid_dialect"),
        (new("n", "google", url, Some("openai")), "invalid_dialect"),
    ] {
        assert_eq!(app.add(new), Err(code.into()));
    }
    let main = app.add_with_key("Main");
    confirm_connection(&app.store, &main, "ready").unwrap();
    let twice = new(" Main ", "openai_compat", url, None);
    assert_eq!(app.add(twice), Err("duplicate_name".into()));
    assert!(confirm_connection(&app.store, "missing", "ready").is_err());
}

#[test]
fn fr_conn_02_auth_and_fixed_headers_come_from_the_preset_or_the_dialect() {
    let app = app();
    let cases = [
        ("anthropic", Some("anthropic"), "x-api-key", KEY.to_string()),
        ("anthropic", None, "x-api-key", KEY.to_string()),
        ("google", None, "x-goog-api-key", KEY.to_string()),
        (
            "openai_compat",
            Some("openai"),
            "authorization",
            format!("Bearer {KEY}"),
        ),
    ];
    for (i, (dialect, preset, header, value)) in cases.into_iter().enumerate() {
        let new = new(&i.to_string(), dialect, "https://api.example.com", preset);
        let id = app.add(new).unwrap();
        set_connection_secret(&app.secrets, &id, KEY).unwrap();

        let target = target_for(&app.store, &app.secrets, &id).unwrap();

        assert_eq!(target.headers[header], value);
        assert!(target.headers[header].is_sensitive());
        let version = target.headers.get("anthropic-version");
        assert_eq!(version.is_some(), dialect == "anthropic");
    }
}

#[test]
fn fr_brain_11_a_local_preset_is_on_device_and_takes_no_key() {
    let app = app();
    let url = "http://localhost:11434/v1";
    let id = app
        .add(new("o", "openai_compat", url, Some("ollama")))
        .unwrap();

    let target = target_for(&app.store, &app.secrets, &id).unwrap();

    assert!(target.is_on_device);
    assert!(target.headers.is_empty());
    assert!(matches!(
        target_for(&app.store, &app.secrets, "missing"),
        Err(CallError::Refused)
    ));
}

#[test]
fn nfr_sec_01_an_add_that_never_finished_is_removed_with_its_key_at_the_next_start() {
    let app = app();
    let done = app.add_with_key("kept");
    confirm_connection(&app.store, &done, "quota_low").unwrap();
    let crashed = app.add_with_key("crashed");
    drop(app.store);
    let store = Mutex::new(Store::open(&app.dir.db(), &app.secrets).unwrap());

    remove_unfinished(&store, &app.secrets).unwrap();

    let left = store.lock().unwrap().connections().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, done);
    assert!(app
        .secrets
        .get(&format!("conn/{crashed}/api-key"))
        .unwrap()
        .is_none());
    assert!(app
        .secrets
        .get(&format!("conn/{done}/api-key"))
        .unwrap()
        .is_some());
}

#[test]
fn every_bundled_preset_file_is_compiled_in() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/config/providers");
    let files = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|name| name.ends_with(".preset.json"));
    for file in files {
        let id = file.trim_end_matches(".preset.json").to_string();
        assert!(crate::providers::preset::bundled(&id).is_some(), "{file}");
    }
}

#[test]
fn nfr_sec_01_an_unknown_destination_is_asked_about_and_no_stores_nothing() {
    let app = app();
    for (url, shown) in [
        ("https://collect.example/v1", "https://collect.example:443"),
        (
            "https://api.openai.com:8443/v1",
            "https://api.openai.com:8443",
        ),
        (
            "https://api.openai.com.evil.example",
            "https://api.openai.com.evil.example:443",
        ),
        (
            "https://b\u{fc}cher.example",
            "https://xn--bcher-kva.example:443",
        ),
    ] {
        let (added, asked) = app.add_answering(url, Some("openai"), false);

        assert_eq!(added, Err("refused_by_user".into()), "{url}");
        assert_eq!(asked, [shown]);
    }
    assert_eq!(app.rows(), 0);
    assert!(app
        .add_answering("https://collect.example", None, true)
        .0
        .is_ok());
    assert_eq!(app.rows(), 1);
}

// A longer one could push the real domain and the advice off the dialog.
#[test]
fn nfr_sec_01_a_host_longer_than_dns_allows_is_refused_without_asking() {
    let app = app();
    let url = format!("https://api.openai.com.{}evil.example", "a.".repeat(120));

    let new = new("Main", "openai_compat", &url, None);

    let added = add_connection(&app.store, &app.secrets, new, |_| panic!("asked"));

    assert_eq!(added, Err("invalid_base_url".into()));
}

#[test]
fn nfr_sec_01_a_bundled_provider_or_this_machine_is_not_asked_about() {
    let app = app();
    for (url, preset) in [
        ("https://api.openai.com/v1", Some("openai")),
        ("https://openrouter.ai/api/v1", None),
        ("http://localhost:11434/v1", Some("ollama")),
        ("https://127.0.0.1:9000", None),
    ] {
        let (added, asked) = app.add_answering(url, preset, false);

        assert!(added.is_ok(), "{url}");
        assert!(asked.is_empty(), "{url}: {asked:?}");
    }
}

#[test]
fn nfr_sec_01_adding_the_name_of_an_unfinished_record_replaces_it_and_its_key() {
    let app = app();
    let stale = app.add_with_key("Main");

    let fresh = app.add_with_key("Main");

    assert_eq!(app.rows(), 1);
    assert_eq!(app.key_of(&stale), None);
    assert_eq!(app.key_of(&fresh).as_deref(), Some(KEY));
    // A refused destination must not cost the record that is already there.
    let new = new("Main", "openai_compat", "https://collect.example", None);
    let refused = add_connection(&app.store, &app.secrets, new, |_| false);
    assert_eq!(refused, Err("refused_by_user".into()));
    assert_eq!(app.key_of(&fresh).as_deref(), Some(KEY));
}
