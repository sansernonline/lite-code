use super::*;
use crate::keychain::{KeychainError, Secret, SecretStore};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

mod archive;
mod attachments;
mod autosave;
mod branches;
mod chat;
mod compactions;
mod context_items;
mod encryption;
mod evals;
mod memory;
mod migrations;
mod network;
mod params;
mod plans;
mod prices;
mod raw_log;
pub(crate) mod usage;

pub const DB_KEY: &str = "db/master-key";

#[derive(Default)]
pub struct MemoryStore(pub Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn set(&self, key: &str, secret: &str) -> std::result::Result<(), KeychainError> {
        self.0.lock().unwrap().insert(key.into(), secret.into());
        Ok(())
    }
    fn get(&self, key: &str) -> std::result::Result<Option<Secret>, KeychainError> {
        let map = self.0.lock().unwrap();
        Ok(map.get(key).map(|s| Secret::new(s.clone())))
    }
    fn delete(&self, key: &str) -> std::result::Result<(), KeychainError> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

impl MemoryStore {
    pub fn value(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
}

/// A fresh directory under the OS temp dir, removed on drop.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("lite-code-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn db(&self) -> PathBuf {
        self.0.join("lite-code.db")
    }

    /// Every byte the store left on disk: the database, its WAL and any backup.
    pub fn all_bytes(&self) -> Vec<u8> {
        std::fs::read_dir(&self.0)
            .unwrap()
            .flat_map(|e| std::fs::read(e.unwrap().path()).unwrap_or_default())
            .collect()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Opens the file with plain SQLite calls, bypassing `Store`, and reads the schema.
pub fn read_schema_with(path: &std::path::Path, key_hex: Option<&str>) -> rusqlite::Result<i64> {
    let conn = rusqlite::Connection::open(path)?;
    if let Some(hex) = key_hex {
        conn.execute_batch(&format!("PRAGMA key = \"x'{hex}'\";"))?;
    }
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
}

pub fn text_json(text: &str) -> String {
    serde_json::json!([{ "type": "text", "text": text }]).to_string()
}

pub fn user_says<'a>(conversation_id: &'a str, content_json: &'a str) -> NewMessage<'a> {
    NewMessage {
        conversation_id,
        parent_id: None,
        role: "user",
        origin: "user",
        content_json,
    }
}

pub fn model_says<'a>(conversation_id: &'a str, content_json: &'a str) -> NewMessage<'a> {
    NewMessage {
        conversation_id,
        parent_id: None,
        role: "assistant",
        origin: "model",
        content_json,
    }
}

/// A conversation in its own new workspace.
pub fn new_conversation(store: &Store, title: &str) -> String {
    let workspace = store
        .create_workspace(&uuid::Uuid::now_v7().to_string())
        .unwrap();
    store.create_conversation(&workspace, title).unwrap()
}

/// `turns` user/assistant pairs, each its own turn; returns the conversation id.
pub fn seed_turns(store: &Store, turns: usize) -> String {
    let conv = new_conversation(store, "seed");
    for i in 1..=turns {
        let ask = text_json(&format!("คำถามที่ {i} — question {i} ✓"));
        let user = store.append_message(&user_says(&conv, &ask)).unwrap();
        store.begin_turn(&conv, &user).unwrap();
        let answer = text_json(&format!("คำตอบที่ {i} — answer {i}"));
        store.append_message(&model_says(&conv, &answer)).unwrap();
    }
    conv
}
