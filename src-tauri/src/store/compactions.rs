//! Summaries sent in the place of a chat's oldest messages (FR-CTX-03, FR-CTX-04). The web view has a
//! model write them; which messages one may stand for is checked here.
use super::branches::BRANCHES;
use super::chat::check_id;
use super::raw_log::new_id;
use super::{now_ms, Result, Store, StoreError};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

const MAX_SUMMARY_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compaction {
    pub id: String,
    /// The last message it stands for, and with it everything before that one in its branch.
    pub through_message_id: String,
    pub message_count: i64,
    pub summary: String,
    /// The user asked for it, so it is used also when everything would fit.
    pub is_by_user: bool,
    /// Questions whose turns were left out when it was made, so it says nothing of them.
    pub without: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCompaction {
    pub through_message_id: String,
    pub summary: String,
    pub tokens_before: i64,
    pub tokens_after: i64,
    /// Questions whose turns were left out of what it sums up.
    #[serde(default)]
    pub without: Vec<String>,
}

/// What the chat says about the turn it was sent with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnCompaction {
    pub id: String,
    pub message_count: i64,
}

impl Store {
    /// Those still in use, oldest first, those of branches not shown included: the caller knows which messages it sends.
    pub fn compactions(&self, conversation_id: &str) -> Result<Vec<Compaction>> {
        check_id(conversation_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT id, covers_json ->> 'throughMessageId', covers_json ->> 'messageCount', summary_text, \
             trigger = 'user', coalesce(covers_json ->> 'without', '[]') \
             FROM context_compactions WHERE conversation_id = ?1 AND reverted_at IS NULL \
             AND json_type(covers_json, '$.throughMessageId') = 'text' \
             AND json_type(covers_json, '$.messageCount') = 'integer' ORDER BY created_at, rowid",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            Ok(Compaction {
                id: r.get(0)?,
                through_message_id: r.get(1)?,
                message_count: r.get(2)?,
                summary: r.get(3)?,
                is_by_user: r.get(4)?,
                without: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// By question.
    pub(super) fn turn_compactions(
        &self,
        conversation_id: &str,
    ) -> Result<HashMap<String, TurnCompaction>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.user_message_id, c.id, c.covers_json ->> 'messageCount' \
             FROM turns t JOIN context_compactions c ON c.id = t.compaction_id \
             WHERE t.conversation_id = ?1 AND c.conversation_id = ?1 \
             AND json_type(c.covers_json, '$.messageCount') = 'integer'",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            let compaction = TurnCompaction {
                id: r.get(1)?,
                message_count: r.get(2)?,
            };
            Ok((r.get(0)?, compaction))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps a summary the user agreed to, and says that this turn is sent with it.
    pub fn save_compaction(&self, turn_id: &str, new: &NewCompaction) -> Result<String> {
        let tx = self.conn.unchecked_transaction()?;
        let chat = self.chat_of_running(turn_id)?;
        let count = self.messages_through(&chat, Some(turn_id), &new.through_message_id)?;
        let id = self.insert_compaction(&chat, "auto_window", count, new)?;
        self.link_compaction(turn_id, &id)?;
        tx.commit()?;
        Ok(id)
    }

    /// Keeps a summary the user asked for between two messages; the next ones are sent with it.
    pub fn save_user_compaction(
        &self,
        conversation_id: &str,
        new: &NewCompaction,
    ) -> Result<String> {
        check_id(conversation_id)?;
        let tx = self.conn.unchecked_transaction()?;
        let count = self.messages_through(conversation_id, None, &new.through_message_id)?;
        let id = self.insert_compaction(conversation_id, "user", count, new)?;
        tx.commit()?;
        Ok(id)
    }

    /// The messages it stood for are sent whole again; the turns already sent with it keep saying so.
    pub fn revert_compaction(&self, compaction_id: &str) -> Result<()> {
        check_id(compaction_id)?;
        let changed = self.conn.execute(
            "UPDATE context_compactions SET reverted_at = ?2 WHERE id = ?1 AND reverted_at IS NULL",
            params![compaction_id, now_ms()],
        )?;
        match changed {
            0 => Err(StoreError::InvalidRecord),
            _ => Ok(()),
        }
    }

    fn insert_compaction(
        &self,
        chat: &str,
        trigger: &str,
        count: i64,
        new: &NewCompaction,
    ) -> Result<String> {
        let is_sound = !new.summary.trim().is_empty()
            && new.summary.len() <= MAX_SUMMARY_BYTES
            && new.tokens_before >= 0
            && new.tokens_after >= 0;
        let ids = self.message_ids(chat)?;
        if !is_sound || new.without.iter().any(|id| !ids.contains(id)) {
            return Err(StoreError::InvalidRecord);
        }
        let id = new_id();
        let covers = json!({
            "throughMessageId": new.through_message_id,
            "messageCount": count,
            "without": new.without,
        })
        .to_string();
        self.conn.execute(
            "INSERT INTO context_compactions (id, conversation_id, trigger, covers_json, summary_text, \
             tokens_before, tokens_after, confirmed_by_user, created_at) \
             VALUES (?1, ?2, ?8, ?3, ?4, ?5, ?6, 1, ?7)",
            params![
                id,
                chat,
                covers,
                new.summary,
                new.tokens_before,
                new.tokens_after,
                now_ms(),
                trigger
            ],
        )?;
        Ok(id)
    }

    /// This turn is sent with a summary made for an earlier one.
    pub fn use_compaction(&self, turn_id: &str, compaction_id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let chat = self.chat_of_running(turn_id)?;
        let kept = self.compactions(&chat)?;
        let compaction = kept
            .iter()
            .find(|c| c.id == compaction_id)
            .ok_or(StoreError::InvalidRecord)?;
        self.messages_through(&chat, Some(turn_id), &compaction.through_message_id)?;
        self.link_compaction(turn_id, compaction_id)?;
        tx.commit()?;
        Ok(())
    }

    fn link_compaction(&self, turn_id: &str, compaction_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE turns SET compaction_id = ?2 WHERE id = ?1",
            [turn_id, compaction_id],
        )?;
        Ok(())
    }

    pub(super) fn chat_of_running(&self, turn_id: &str) -> Result<String> {
        check_id(turn_id)?;
        let chat = self
            .conn
            .query_row(
                "SELECT conversation_id FROM turns WHERE id = ?1 AND status = 'running'",
                [turn_id],
                |r| r.get(0),
            )
            .optional()?;
        chat.ok_or(StoreError::InvalidRecord)
    }

    /// How many questions and answers there are up to `message_id`, which has to be shown in the chat
    /// and, for a turn, come before its own question.
    fn messages_through(&self, chat: &str, turn_id: Option<&str>, message_id: &str) -> Result<i64> {
        check_id(message_id)?;
        let sql = format!(
            "{BRANCHES} SELECT count(*) FROM messages m, \
               (SELECT created_at, rowid AS place FROM messages \
                WHERE id = ?3 AND conversation_id = ?1 AND id NOT IN (SELECT id FROM hidden)) upto \
             WHERE m.conversation_id = ?1 AND m.role IN ('user', 'assistant') \
             AND m.id NOT IN (SELECT id FROM hidden) \
             AND (m.created_at, m.rowid) <= (upto.created_at, upto.place) \
             AND (?2 IS NULL OR EXISTS (SELECT 1 FROM messages q \
               JOIN turns t ON t.user_message_id = q.id WHERE t.id = ?2 \
               AND (upto.created_at, upto.place) < (q.created_at, q.rowid)))"
        );
        let count: i64 = self
            .conn
            .query_row(&sql, params![chat, turn_id, message_id], |r| r.get(0))?;
        if count == 0 {
            return Err(StoreError::InvalidRecord);
        }
        Ok(count)
    }
}
