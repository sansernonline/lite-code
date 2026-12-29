//! What Mini Brain keeps: its settings and one decision per turn (FR-BRAIN-02, 07, 10).
use super::chat::text_of;
use super::{now_ms, NewUsage, Result, Store, StoreError};
use crate::keychain::redact;
use rusqlite::{params, OptionalExtension, Row};
use serde_json::{json, Value};

/// The turn Mini Brain is asked about.
pub struct BrainTurn {
    pub conversation_id: String,
    /// What the user typed, and nothing a tool or a file said.
    pub text: String,
    pub is_running: bool,
    /// The chat's own switch; `None` follows the app's.
    pub is_chat_enabled: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct BrainDecision {
    pub turn_id: String,
    pub intent: Option<String>,
    pub intent_confidence: Option<f64>,
    pub original_text: String,
    pub duration_ms: i64,
    pub is_schema_valid: bool,
    pub fallback: String,
    /// Why the step was skipped, from the closed list of `brain::Reason`.
    pub reason: Option<String>,
    pub connection_id: Option<String>,
    pub model: Option<String>,
    /// The check that `model` runs on this machine passed.
    pub is_on_device: bool,
    pub prompt_versions_json: String,
}

impl Store {
    pub fn setting(&self, key: &str) -> Result<Option<Value>> {
        let sql = "SELECT value_json FROM app_settings WHERE key = ?1";
        let text: Option<String> = self.conn.query_row(sql, [key], |r| r.get(0)).optional()?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }

    pub fn save_setting(&self, key: &str, value: &Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT (key) DO UPDATE SET value_json = ?2, updated_at = ?3, revision = revision + 1",
            params![key, value.to_string(), now_ms()],
        )?;
        Ok(())
    }

    /// All of them or none.
    pub fn save_settings(&self, entries: &[(&str, Value)]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (key, value) in entries {
            self.save_setting(key, value)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Security finding 73: a choice does not outlive its connection, or another one brought back
    /// under the same id would inherit it. The caller's transaction holds both changes.
    pub(super) fn clear_brain_choice(&self, connection_id: &str) -> Result<()> {
        if self.setting("brain.connectionId")? == Some(json!(connection_id)) {
            self.save_setting("brain.connectionId", &json!(""))?;
            self.save_setting("brain.model", &json!(""))?;
        }
        Ok(())
    }

    pub fn chat_brain_enabled(&self, conversation_id: &str) -> Result<Option<bool>> {
        let sql = "SELECT brain_enabled FROM conversations WHERE id = ?1";
        self.conn
            .query_row(sql, [conversation_id], |r| r.get(0))
            .optional()?
            .ok_or(StoreError::InvalidRecord)
    }

    pub fn save_chat_brain_enabled(
        &self,
        conversation_id: &str,
        is_enabled: Option<bool>,
    ) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE conversations SET brain_enabled = ?2, revision = revision + 1 WHERE id = ?1",
            params![conversation_id, is_enabled],
        )?;
        (changed == 1)
            .then_some(())
            .ok_or(StoreError::InvalidRecord)
    }

    pub fn brain_turn(&self, turn_id: &str) -> Result<BrainTurn> {
        let sql = "SELECT t.conversation_id, m.content_json, t.status, c.brain_enabled \
                   FROM turns t JOIN messages m ON m.id = t.user_message_id \
                   JOIN conversations c ON c.id = t.conversation_id WHERE t.id = ?1";
        let row = self
            .conn
            .query_row(sql, [turn_id], |r| {
                let turn = BrainTurn {
                    conversation_id: r.get(0)?,
                    text: String::new(),
                    is_running: r.get::<_, String>(2)? == "running",
                    is_chat_enabled: r.get(3)?,
                };
                Ok((turn, r.get::<_, String>(1)?))
            })
            .optional()?;
        let (mut turn, content_json) = row.ok_or(StoreError::InvalidRecord)?;
        turn.text = text_of(&content_json)?;
        Ok(turn)
    }

    /// FR-BRAIN-07: the turn says the user skipped Mini Brain.
    pub fn mark_direct_send(&self, turn_id: &str) -> Result<()> {
        let sql = "UPDATE turns SET direct_send = 1 WHERE id = ?1";
        self.conn.execute(sql, [turn_id])?;
        Ok(())
    }

    /// With the record of the call it took, in one commit: the send waits for this.
    pub fn save_brain_decision(&self, d: &BrainDecision, usage: Option<&NewUsage>) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        // The figures are for the screens: a record that cannot be written does not stop the turn.
        let _ = usage.map(|usage| self.add_usage(usage));
        self.conn.execute(
            "INSERT INTO brain_decisions (turn_id, intent, intent_confidence, original_text, \
             duration_ms, schema_valid, fallback, connection_id, model, prompt_versions_json, reason, \
             is_on_device) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                d.turn_id,
                d.intent,
                d.intent_confidence,
                redact(&d.original_text),
                d.duration_ms,
                d.is_schema_valid,
                d.fallback,
                d.connection_id,
                d.model.as_deref().map(redact),
                d.prompt_versions_json,
                d.reason,
                d.is_on_device,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn brain_decision(&self, turn_id: &str) -> Result<Option<BrainDecision>> {
        let sql = "SELECT turn_id, intent, intent_confidence, original_text, duration_ms, \
                   schema_valid, fallback, connection_id, model, prompt_versions_json, reason, is_on_device \
                   FROM brain_decisions WHERE turn_id = ?1";
        let row = self.conn.query_row(sql, [turn_id], read_decision);
        Ok(row.optional()?)
    }

    /// Without what was typed. The ids of turns grow with time (UUID v7).
    pub fn newest_brain_decision(&self) -> Result<Option<BrainDecision>> {
        let sql = "SELECT turn_id, intent, intent_confidence, '', duration_ms, \
                   schema_valid, fallback, connection_id, model, prompt_versions_json, reason, is_on_device \
                   FROM brain_decisions ORDER BY turn_id DESC LIMIT 1";
        Ok(self.conn.query_row(sql, [], read_decision).optional()?)
    }

    /// Of the calls that a send waited for, that reached the model and that the user did not stop, newest
    /// first. An import may take the decision away, and with it what the call was for.
    pub fn brain_times(&self, limit: u32) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT total_ms FROM usage_records WHERE kind = 'brain' AND total_ms IS NOT NULL \
             AND ifnull(error_code, '') NOT IN ('cancelled', 'unreachable') \
             AND EXISTS (SELECT 1 FROM brain_decisions d \
             WHERE d.turn_id = usage_records.turn_id AND d.reason IS NOT 'too_slow') \
             ORDER BY created_at DESC, rowid DESC LIMIT ?1",
        )?;
        let times = stmt.query_map([limit], |r| r.get(0))?;
        Ok(times.collect::<rusqlite::Result<_>>()?)
    }
}

fn read_decision(r: &Row) -> rusqlite::Result<BrainDecision> {
    Ok(BrainDecision {
        turn_id: r.get(0)?,
        intent: r.get(1)?,
        intent_confidence: r.get(2)?,
        original_text: r.get(3)?,
        duration_ms: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
        is_schema_valid: r.get(5)?,
        fallback: r.get(6)?,
        connection_id: r.get(7)?,
        model: r.get(8)?,
        prompt_versions_json: r.get(9)?,
        reason: r.get(10)?,
        is_on_device: r.get(11)?,
    })
}
