//! What the chat page reads and writes (FR-CTX-15). The web view is not trusted: every id, size and
//! shape is checked here, and only canonical blocks are stored.
use super::raw_log::new_id;
use super::{now_ms, NewMessage, Result, Store, StoreError};
use crate::keychain::redact;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_CONTENT_BYTES: usize = 4 * 1024 * 1024;
const MAX_TITLE_CHARS: usize = 200;
const MAX_LABEL_CHARS: usize = 200;
/// The workspace of chats that belong to no project (DATA-DICTIONARY 4.4.2).
const DEFAULT_WORKSPACE: &str = "แชตอื่น";
// simple: the newest ones only; paging when someone has more.
const MAX_CONVERSATIONS: u32 = 200;
const MAX_MESSAGES: u32 = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
}

/// The figures of the request that wrote an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageUsage {
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub estimated: bool,
    pub cost_usd_micros: Option<i64>,
    pub ttft_ms: Option<i64>,
    pub total_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub role: String,
    pub origin: String,
    pub content_json: String,
    pub status: String,
    pub created_at: i64,
    pub model_label: Option<String>,
    pub turn_status: Option<String>,
    pub error_code: Option<String>,
    pub usage: Option<MessageUsage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnStarted {
    pub turn_id: String,
    pub message_id: String,
}

/// The blocks a chat can produce (API-SPEC 5.3). A provider's own shape does not parse.
#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[allow(dead_code)]
enum Block {
    Text {
        text: String,
        provider_format: Option<String>,
        opaque: Option<String>,
    },
    Reasoning {
        text: String,
        is_redacted: Option<bool>,
        provider_format: Option<String>,
        opaque: Option<String>,
    },
    ToolUse {
        call_id: String,
        name: String,
        args: Option<serde_json::Value>,
        provider_format: Option<String>,
        opaque: Option<String>,
    },
}

fn blocks(content_json: &str) -> Result<Vec<Block>> {
    if content_json.len() > MAX_CONTENT_BYTES {
        return Err(StoreError::InvalidRecord);
    }
    serde_json::from_str(content_json).map_err(|_| StoreError::InvalidRecord)
}

/// An imported message has to be one the app could have written: the user's own or a model's answer,
/// in canonical blocks. A file cannot add a system or tool message that would reach a model.
pub(super) fn check_imported(
    role: &str,
    origin: &str,
    content_json: &str,
    model_label: &str,
) -> Result<()> {
    let is_ours = matches!((role, origin), ("user", "user") | ("assistant", "model"));
    if !is_ours || model_label.chars().count() > MAX_LABEL_CHARS {
        return Err(StoreError::InvalidArchive);
    }
    // No size limit here: the archive's line limit bounds it, and a long message must come back.
    serde_json::from_str::<Vec<Block>>(content_json)
        .map(drop)
        .map_err(|_| StoreError::InvalidArchive)
}

/// What a crash, a closed window or a copy taken mid-answer cut off is over.
pub(super) fn end_interrupted(conn: &Connection) -> Result<()> {
    conn.execute(
        "UPDATE messages SET status = 'partial' WHERE status = 'streaming'",
        [],
    )?;
    conn.execute(
        "UPDATE turns SET status = 'error', error_code = 'interrupted', ended_at = ?1 \
         WHERE status = 'running'",
        [now_ms()],
    )?;
    Ok(())
}

/// Only the form the app writes.
fn check_id(id: &str) -> Result<()> {
    Uuid::parse_str(id)
        .is_ok_and(|parsed| parsed.to_string() == id)
        .then_some(())
        .ok_or(StoreError::InvalidRecord)
}

fn read_message(r: &Row) -> rusqlite::Result<ChatMessage> {
    let usage_id: Option<String> = r.get(9)?;
    let usage = match usage_id {
        None => None,
        Some(_) => Some(MessageUsage {
            tokens_in: r.get(10)?,
            tokens_out: r.get(11)?,
            estimated: r.get(12)?,
            cost_usd_micros: r.get(13)?,
            ttft_ms: r.get(14)?,
            total_ms: r.get(15)?,
        }),
    };
    Ok(ChatMessage {
        id: r.get(0)?,
        role: r.get(1)?,
        origin: r.get(2)?,
        content_json: r.get(3)?,
        status: r.get(4)?,
        created_at: r.get(5)?,
        model_label: r.get(6)?,
        turn_status: r.get(7)?,
        error_code: r.get(8)?,
        usage,
    })
}

impl Store {
    fn default_workspace(&self) -> Result<String> {
        let sql = "SELECT id FROM workspaces WHERE name = ?1";
        let found = self
            .conn
            .query_row(sql, [DEFAULT_WORKSPACE], |r| r.get(0))
            .optional()?;
        match found {
            Some(id) => Ok(id),
            None => self.create_workspace(DEFAULT_WORKSPACE),
        }
    }

    pub fn new_conversation(&self, title: &str) -> Result<String> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
            return Err(StoreError::InvalidRecord);
        }
        self.create_conversation(&self.default_workspace()?, title)
    }

    /// The most recently used first.
    pub fn conversations(&self) -> Result<Vec<ConversationSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, updated_at FROM conversations \
             ORDER BY updated_at DESC, rowid DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([MAX_CONVERSATIONS], |r| {
            Ok(ConversationSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                updated_at: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Oldest first; an answer comes with its turn's outcome and its request's figures.
    pub fn chat_messages(&self, conversation_id: &str) -> Result<Vec<ChatMessage>> {
        check_id(conversation_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.role, m.origin, m.content_json, m.status, m.created_at, m.model_label, \
             t.status, t.error_code, u.id, u.tokens_in, u.tokens_out, u.estimated, \
             u.cost_usd_micros, u.ttft_ms, u.total_ms \
             FROM (SELECT rowid AS seq, * FROM messages WHERE conversation_id = ?1 \
                   ORDER BY created_at DESC, rowid DESC LIMIT ?2) m \
             LEFT JOIN turns t ON m.role = 'assistant' AND t.user_message_id = m.parent_id \
             LEFT JOIN usage_records u ON u.id = \
                   (SELECT id FROM usage_records WHERE turn_id = t.id ORDER BY rowid DESC LIMIT 1) \
             ORDER BY m.created_at, m.seq",
        )?;
        let rows = stmt.query_map(params![conversation_id, MAX_MESSAGES], read_message)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Stores the user's message and opens its turn, both or neither: nothing is sent before this.
    pub fn start_turn(&self, conversation_id: &str, content_json: &str) -> Result<TurnStarted> {
        check_id(conversation_id)?;
        if blocks(content_json)?.is_empty() {
            return Err(StoreError::InvalidRecord);
        }
        let tx = self.conn.unchecked_transaction()?;
        let changed = tx.execute(
            "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
            params![conversation_id, now_ms()],
        )?;
        if changed == 0 {
            return Err(StoreError::InvalidRecord);
        }
        let parent: Option<String> = tx
            .query_row(
                "SELECT id FROM messages WHERE conversation_id = ?1 \
                 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                [conversation_id],
                |r| r.get(0),
            )
            .optional()?;
        let message_id = self.append_message(&NewMessage {
            conversation_id,
            parent_id: parent.as_deref(),
            role: "user",
            origin: "user",
            content_json,
        })?;
        let turn_id = self.begin_turn(conversation_id, &message_id)?;
        tx.commit()?;
        Ok(TurnStarted {
            turn_id,
            message_id,
        })
    }

    /// The turn's answer. It may be rewritten while `streaming`; any other status is final and ends
    /// the turn if the trace has not already.
    pub fn save_answer(
        &self,
        turn_id: &str,
        content_json: &str,
        status: &str,
        model_label: &str,
    ) -> Result<()> {
        check_id(turn_id)?;
        blocks(content_json)?;
        let is_known = matches!(status, "streaming" | "partial" | "complete" | "error");
        if !is_known || model_label.chars().count() > MAX_LABEL_CHARS {
            return Err(StoreError::InvalidRecord);
        }
        let tx = self.conn.unchecked_transaction()?;
        let (conversation_id, question, turn_status): (String, String, String) = tx
            .query_row(
                "SELECT conversation_id, user_message_id, status FROM turns WHERE id = ?1",
                [turn_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or(StoreError::InvalidRecord)?;
        let saved: Option<String> = tx
            .query_row(
                "SELECT id FROM messages WHERE parent_id = ?1 AND role = 'assistant'",
                [&question],
                |r| r.get(0),
            )
            .optional()?;
        match saved {
            // The trigger refuses a row that is no longer streaming.
            Some(id) => tx.execute(
                "UPDATE messages SET content_json = ?2, status = ?3 WHERE id = ?1",
                params![id, content_json, status],
            )?,
            // A first answer for a turn that is over would be a second one, or a late one.
            None if turn_status != "running" => return Err(StoreError::InvalidRecord),
            None => tx.execute(
                "INSERT INTO messages (id, conversation_id, parent_id, role, origin, content_json, \
                 status, model_label, created_at) \
                 VALUES (?1, ?2, ?3, 'assistant', 'model', ?4, ?5, ?6, ?7)",
                params![
                    new_id(),
                    conversation_id,
                    question,
                    content_json,
                    status,
                    redact(model_label),
                    now_ms()
                ],
            )?,
        };
        if status != "streaming" {
            let outcome = if status == "complete" {
                "done"
            } else {
                "error"
            };
            tx.execute(
                "UPDATE turns SET status = ?2, ended_at = ?3 WHERE id = ?1 AND status = 'running'",
                params![turn_id, outcome, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// At start, before anything is sent: what a crash or a closed window cut off is over.
    pub fn recover_interrupted(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        end_interrupted(&tx)?;
        tx.commit()?;
        Ok(())
    }
}
