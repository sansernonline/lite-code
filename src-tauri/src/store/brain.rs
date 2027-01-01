//! What Mini Brain keeps: its settings and one decision per turn (FR-BRAIN-02, 07, 10).
use super::chat::{text_of, write_answer};
use super::memory::USED;
use super::usage::MAX_FIGURE;
use super::{now_ms, NewUsage, Result, Store, StoreError};
use crate::keychain::redact;
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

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
    /// Why the message was not looked at, when that was tried.
    pub rewrite_reason: Option<String>,
    /// What was offered; sent only when `rewrite_result` says so.
    pub rewritten_text: Option<String>,
    pub edited_text: Option<String>,
    pub rewrite_result: String,
    pub rewrite_ms: Option<i64>,
    pub route: BrainRoute,
    pub context: BrainContext,
}

/// Which older turns the question needs besides those the app chose (FR-BRAIN-03, FR-CTX-17).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrainContext {
    /// Why nothing came of it, when it was tried.
    pub reason: Option<String>,
    /// `None`: no older turn was asked about.
    pub took_ms: Option<i64>,
    /// Turns that were named.
    pub count: Option<i64>,
}

/// Whether what is remembered already answers the question (FR-BRAIN-13).
#[derive(Debug, Clone, Default)]
pub struct BrainRoute {
    pub is_answered: bool,
    /// Why that was not found out, when it was tried.
    pub reason: Option<String>,
    /// `None`: it was not a question to look at.
    pub took_ms: Option<i64>,
    pub confidence: Option<f64>,
    /// The least the user had set.
    pub min: Option<f64>,
    pub tokens: Option<i64>,
}

/// What is shown under an answer of Mini Brain's own.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainAnswer {
    pub confidence: f64,
    pub tokens: Option<i64>,
    pub total_ms: i64,
}

/// Mini Brain's own answer, and what the large model would have cost; `None` when its price is unknown.
pub struct BrainReply {
    pub text: String,
    pub saved_micros: Option<i64>,
}

/// Of every question kept here that has an answer. One asked again counts once, and as the large model's
/// when that answered or was paid for.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainStats {
    pub answered_count: i64,
    pub self_answered_count: i64,
    pub saved_usd_micros: i64,
    /// Of its own answers, those without a known saving.
    pub unknown_saving_count: i64,
}

/// Under which Mini Brain's own answers are stored.
pub const BRAIN_LABEL: &str = "Mini Brain";
/// As many facts as a small model reads in the time there is, the newest first.
const MAX_FACTS: i64 = 12;
const MAX_FACT_CHARS: i64 = 160;

impl BrainDecision {
    /// Once per turn, whatever came of it.
    pub fn is_rewrite_asked(&self) -> bool {
        self.rewrite_ms.is_some()
    }
}

/// What the user did with an adjusted message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewriteChoice {
    Accept,
    Edit,
    Reject,
}

/// Of what the user said before; the newest questions of a long chat are enough.
const MAX_SAID: i64 = 4;
/// "ลองต่อ" (src/ui/chat/live/thread-view.ts): the app's words, not the user's.
const RESUME_TEXT: &str = "ลองต่อจากคำตอบที่ค้างไว้";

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

    /// Of the turn's chat, oldest first: Mini Brain's and the user's notes of this chat, then the last
    /// questions before this one. Only the user's own words: none that came with a file, and not the
    /// app's go-ahead for a plan nor comments that quote the model.
    pub fn said_before(&self, turn_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT i.content_text FROM memory_items i JOIN turns t \
             ON t.conversation_id = i.conversation_id \
             WHERE t.id = ?1 AND i.tier = 'session' AND i.enabled = 1 AND i.is_from_file = 0 \
             ORDER BY i.created_at, i.rowid",
        )?;
        let notes = stmt.query_map([turn_id], |r| r.get(0))?;
        let mut said = notes.collect::<rusqlite::Result<Vec<String>>>()?;
        // `UNION`: a file can hold a message that is its own parent.
        let mut stmt = self.conn.prepare(
            "WITH RECURSIVE before (id, parent_id) AS ( \
               SELECT m.id, m.parent_id FROM messages m JOIN turns t ON t.user_message_id = m.id \
                 WHERE t.id = ?1 \
               UNION SELECT m.id, m.parent_id FROM messages m JOIN before b ON m.id = b.parent_id) \
             SELECT m.content_json FROM before b JOIN messages m ON m.id = b.id \
             WHERE m.role = 'user' \
             AND m.id <> (SELECT user_message_id FROM turns WHERE id = ?1) \
             AND NOT EXISTS (SELECT 1 FROM turns q JOIN plan_docs p ON p.conversation_id = q.conversation_id \
               WHERE q.user_message_id = m.id AND (p.run_turn_id = q.id OR p.turn_id = q.id AND p.rev > 1)) \
             ORDER BY m.created_at DESC, m.rowid DESC LIMIT ?2",
        )?;
        let asked = stmt.query_map(params![turn_id, MAX_SAID], |r| r.get::<_, String>(0))?;
        let mut questions = Vec::new();
        for content in asked {
            questions.push(text_of(&content?)?);
        }
        questions.retain(|text| text != RESUME_TEXT);
        said.extend(questions.into_iter().rev());
        Ok(said)
    }

    /// What came of looking at the message: `ended` is why it was not, how long it took and the prompt.
    pub fn save_rewrite(
        &self,
        turn_id: &str,
        offered: Option<&str>,
        (reason, took_ms, version): (Option<&str>, i64, Option<&str>),
        usage: Option<&NewUsage>,
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let _ = usage.map(|usage| self.add_usage(usage));
        self.conn.execute(
            "UPDATE brain_decisions SET rewritten_text = ?2, rewrite_reason = ?3, rewrite_ms = ?4, \
             prompt_versions_json = json_set(prompt_versions_json, '$.rewrite', ?5) WHERE turn_id = ?1",
            params![turn_id, offered.map(redact), reason, took_ms, version],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Once, and only while the turn waits to be sent.
    pub fn decide_rewrite(
        &self,
        turn_id: &str,
        choice: RewriteChoice,
        edited_text: Option<&str>,
    ) -> Result<()> {
        let edited = edited_text.map(str::trim).filter(|text| !text.is_empty());
        let (result, edited) = match (choice, edited) {
            (RewriteChoice::Accept, None) => ("accepted", None),
            (RewriteChoice::Reject, None) => ("rejected", None),
            (RewriteChoice::Edit, Some(text)) => ("edited", Some(redact(text))),
            _ => return Err(StoreError::InvalidRecord),
        };
        let changed = self.conn.execute(
            "UPDATE brain_decisions SET rewrite_result = ?2, edited_text = ?3 WHERE turn_id = ?1 \
             AND rewritten_text IS NOT NULL AND rewrite_result = 'none' \
             AND EXISTS (SELECT 1 FROM turns WHERE id = ?1 AND status = 'running')",
            params![turn_id, result, edited],
        )?;
        (changed == 1)
            .then_some(())
            .ok_or(StoreError::InvalidRecord)
    }

    /// What may answer a question of this turn's chat, oldest first: as `use_memories`, but nothing from
    /// a file, which others may have written.
    pub fn facts_for(&self, conversation_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT content_text FROM memory_items WHERE {USED} AND is_from_file = 0 \
             AND length(content_text) <= ?2 ORDER BY created_at DESC, rowid DESC LIMIT ?3"
        ))?;
        let limits = params![conversation_id, MAX_FACT_CHARS, MAX_FACTS];
        let facts = stmt.query_map(limits, |r| r.get(0))?;
        let mut facts = facts.collect::<rusqlite::Result<Vec<String>>>()?;
        facts.reverse();
        Ok(facts)
    }

    /// What came of looking at the question. With `answer` the turn ends here, in the same commit: no
    /// answer stands without its label, and none is labelled that is not there.
    pub fn save_route(
        &self,
        turn_id: &str,
        route: &BrainRoute,
        version: Option<&str>,
        answer: Option<&BrainReply>,
        usage: Option<&NewUsage>,
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        if answer.is_some() && !self.brain_turn(turn_id)?.is_running {
            return Err(StoreError::InvalidRecord);
        }
        let _ = usage.map(|usage| self.add_usage(usage));
        self.conn.execute(
            "UPDATE brain_decisions SET answered_by_brain = ?2, route_reason = ?3, route_ms = ?4, \
             route_confidence = ?5, route_min = ?6, route_tokens = ?7, est_saved_micros = ?9, \
             prompt_versions_json = json_set(prompt_versions_json, '$.route', ?8) WHERE turn_id = ?1",
            params![
                turn_id,
                answer.is_some(),
                route.reason,
                route.took_ms,
                route.confidence,
                route.min,
                route.tokens,
                version,
                answer.and_then(|reply| reply.saved_micros)
            ],
        )?;
        if let Some(BrainReply { text, .. }) = answer {
            let content = json!([{ "type": "text", "text": text }]).to_string();
            write_answer(&tx, turn_id, &content, "complete", BRAIN_LABEL)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// What came of asking about the older turns.
    pub fn save_brain_context(
        &self,
        turn_id: &str,
        context: &BrainContext,
        version: Option<&str>,
        usage: Option<&NewUsage>,
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let _ = usage.map(|usage| self.add_usage(usage));
        self.conn.execute(
            "UPDATE brain_decisions SET context_reason = ?2, context_ms = ?3, context_count = ?4, \
             prompt_versions_json = json_set(prompt_versions_json, '$.context', ?5) WHERE turn_id = ?1",
            params![turn_id, context.reason, context.took_ms, context.count, version],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// A question is joined with the one its branch row names, one step only, when both stand at the same
    /// place of one chat. An answer cut short counts against Mini Brain when its request, or the one
    /// that shortened the history for it, was sent: it was paid for.
    pub fn brain_stats(&self) -> Result<BrainStats> {
        let sql = "WITH questions AS ( \
               SELECT min(ifnull(d.answered_by_brain, 0)) AS is_own, max(d.est_saved_micros) AS saved \
               FROM turns t JOIN messages m ON m.id = t.user_message_id \
               LEFT JOIN brain_decisions d ON d.turn_id = t.id \
               LEFT JOIN message_branches b ON b.message_id = m.id \
               LEFT JOIN messages f ON f.id = b.branch_of \
                 AND f.conversation_id = m.conversation_id AND f.parent_id IS m.parent_id \
               WHERE t.status = 'done' OR EXISTS (SELECT 1 FROM usage_records u \
                 WHERE u.turn_id = t.id AND u.kind IN ('chat', 'summary') AND u.tokens_in IS NOT 0) \
               GROUP BY ifnull(f.id, m.id) HAVING max(t.status = 'done')) \
             SELECT count(*), ifnull(sum(is_own), 0), total(saved) FILTER (WHERE is_own), \
               count(*) FILTER (WHERE is_own AND saved IS NULL) \
             FROM questions";
        Ok(self.conn.query_row(sql, [], |r| {
            Ok(BrainStats {
                answered_count: r.get(0)?,
                self_answered_count: r.get(1)?,
                // As `cost_by_model`: `total` cannot overflow.
                saved_usd_micros: (r.get::<_, f64>(2)? as i64).min(MAX_FIGURE),
                unknown_saving_count: r.get(3)?,
            })
        })?)
    }

    /// By question: the figures of the answers Mini Brain gave itself.
    pub(super) fn brain_answers(
        &self,
        conversation_id: &str,
    ) -> Result<HashMap<String, BrainAnswer>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.user_message_id, d.route_confidence, d.route_tokens, \
             ifnull(d.duration_ms, 0) + d.route_ms \
             FROM turns t JOIN brain_decisions d ON d.turn_id = t.id \
             WHERE t.conversation_id = ?1 AND d.answered_by_brain = 1 \
             AND d.route_confidence IS NOT NULL AND d.route_ms IS NOT NULL",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            let answer = BrainAnswer {
                confidence: r.get(1)?,
                tokens: r.get(2)?,
                total_ms: r.get(3)?,
            };
            Ok((r.get(0)?, answer))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn is_rewrite_auto(&self, conversation_id: &str) -> Result<bool> {
        let sql = "SELECT rewrite_auto FROM conversations WHERE id = ?1";
        self.conn
            .query_row(sql, [conversation_id], |r| r.get(0))
            .optional()?
            .ok_or(StoreError::InvalidRecord)
    }

    pub fn save_rewrite_auto(&self, conversation_id: &str, is_auto: bool) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE conversations SET rewrite_auto = ?2, revision = revision + 1 WHERE id = ?1",
            params![conversation_id, is_auto],
        )?;
        (changed == 1)
            .then_some(())
            .ok_or(StoreError::InvalidRecord)
    }

    /// By question: what the model was given in its place. A question asked again has the words of the
    /// first of its group, unless it has its own.
    pub(super) fn sent_texts(&self, conversation_id: &str) -> Result<HashMap<String, String>> {
        let mut stmt = self.conn.prepare(
            "WITH sent (id, text) AS ( \
               SELECT t.user_message_id, coalesce(d.edited_text, d.rewritten_text) \
               FROM turns t JOIN brain_decisions d ON d.turn_id = t.id \
               WHERE t.conversation_id = ?1 AND d.rewrite_result IN ('accepted', 'edited')) \
             SELECT id, text FROM sent WHERE text IS NOT NULL \
             UNION ALL SELECT b.message_id, s.text FROM message_branches b JOIN sent s ON s.id = b.branch_of \
             WHERE s.text IS NOT NULL AND b.message_id NOT IN (SELECT id FROM sent)",
        )?;
        let rows = stmt.query_map([conversation_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What the model is given in place of the question of this turn, if anything.
    pub fn sent_text(&self, turn_id: &str) -> Result<Option<String>> {
        let sql = "SELECT conversation_id, user_message_id FROM turns WHERE id = ?1";
        let (conversation_id, question): (String, String) =
            self.conn
                .query_row(sql, [turn_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(self.sent_texts(&conversation_id)?.remove(&question))
    }

    pub fn brain_decision(&self, turn_id: &str) -> Result<Option<BrainDecision>> {
        let sql = "SELECT turn_id, intent, intent_confidence, original_text, duration_ms, \
                   schema_valid, fallback, connection_id, model, prompt_versions_json, reason, is_on_device, \
                   rewrite_reason, rewritten_text, edited_text, rewrite_result, rewrite_ms, answered_by_brain, \
                   route_reason, route_ms, route_confidence, route_min, route_tokens, \
                   context_reason, context_ms, context_count \
                   FROM brain_decisions WHERE turn_id = ?1";
        let row = self.conn.query_row(sql, [turn_id], read_decision);
        Ok(row.optional()?)
    }

    /// Without what was typed. The ids of turns grow with time (UUID v7).
    pub fn newest_brain_decision(&self) -> Result<Option<BrainDecision>> {
        let sql = "SELECT turn_id, intent, intent_confidence, '', duration_ms, \
                   schema_valid, fallback, connection_id, model, prompt_versions_json, reason, is_on_device, \
                   rewrite_reason, NULL, NULL, rewrite_result, rewrite_ms, answered_by_brain, \
                   route_reason, route_ms, route_confidence, route_min, route_tokens, \
                   context_reason, context_ms, context_count \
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
        rewrite_reason: r.get(12)?,
        rewritten_text: r.get(13)?,
        edited_text: r.get(14)?,
        rewrite_result: r.get(15)?,
        rewrite_ms: r.get(16)?,
        route: BrainRoute {
            is_answered: r.get(17)?,
            reason: r.get(18)?,
            took_ms: r.get(19)?,
            confidence: r.get(20)?,
            min: r.get(21)?,
            tokens: r.get(22)?,
        },
        context: BrainContext {
            reason: r.get(23)?,
            took_ms: r.get(24)?,
            count: r.get(25)?,
        },
    })
}
