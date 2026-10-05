use super::{now_ms, Result, Store};
use rusqlite::params;
use uuid::Uuid;

pub struct NewMessage<'a> {
    pub conversation_id: &'a str,
    pub parent_id: Option<&'a str>,
    pub role: &'a str,
    pub origin: &'a str,
    pub content_json: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub parent_id: Option<String>,
    pub role: String,
    pub origin: String,
    pub content_json: String,
    pub status: String,
    pub created_at: i64,
}

/// The raw log (FR-CTX-15): insert and read only. Nothing here updates or deletes a message,
/// and the triggers in message.sql refuse it from anywhere else (FR-CTX-20).
impl Store {
    pub fn create_workspace(&self, name: &str) -> Result<String> {
        let id = new_id();
        self.conn.execute(
            "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![id, name, now_ms()],
        )?;
        Ok(id)
    }

    pub fn create_conversation(&self, workspace_id: &str, title: &str) -> Result<String> {
        let id = new_id();
        self.conn.execute(
            "INSERT INTO conversations (id, workspace_id, title, created_at, updated_at)              VALUES (?1, ?2, ?3, ?4, ?4)",
            params![id, workspace_id, title, now_ms()],
        )?;
        Ok(id)
    }

    pub fn conversation_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM conversations", [], |r| r.get(0))?)
    }

    pub fn append_message(&self, m: &NewMessage) -> Result<String> {
        let id = new_id();
        self.conn.execute(
            "INSERT INTO messages              (id, conversation_id, parent_id, role, origin, content_json, created_at)              VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, m.conversation_id, m.parent_id, m.role, m.origin, m.content_json, now_ms()],
        )?;
        Ok(id)
    }

    /// Every message in insert order, byte for byte as stored (FR-CTX-20).
    pub fn raw_log(&self, conversation_id: &str) -> Result<Vec<Message>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, conversation_id, parent_id, role, origin, content_json, status, created_at              FROM messages WHERE conversation_id = ?1 ORDER BY created_at, rowid",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            Ok(Message {
                id: r.get(0)?,
                conversation_id: r.get(1)?,
                parent_id: r.get(2)?,
                role: r.get(3)?,
                origin: r.get(4)?,
                content_json: r.get(5)?,
                status: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn begin_turn(&self, conversation_id: &str, user_message_id: &str) -> Result<String> {
        let id = new_id();
        self.conn.execute(
            "INSERT INTO turns (id, conversation_id, user_message_id, started_at)              VALUES (?1, ?2, ?3, ?4)",
            params![id, conversation_id, user_message_id, now_ms()],
        )?;
        Ok(id)
    }
}

/// UUID v7: time-ordered primary keys (DATA-DICTIONARY 1.2).
pub(super) fn new_id() -> String {
    Uuid::now_v7().to_string()
}
