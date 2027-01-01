//! The messages waiting for a chat to finish (FR-QUEUE-01..03). The limits and the rules of what may
//! be sent are here, not on the screen. Errors are codes: no queued text goes out in one.
use super::chat::check_id;
use super::raw_log::new_id;
use super::{now_ms, Result, Store, StoreError, TurnStarted};
use crate::policy::CautionLevel;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

const MAX_QUEUED: i64 = 20;
const MAX_TEXT_CHARS: usize = 100_000;
const MAX_MODEL_CHARS: usize = 400;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub item_id: String,
    pub text: String,
    pub model_choice_id: String,
    pub model_label: String,
    pub is_local: bool,
    pub is_raw: bool,
    pub caution_level: String,
    pub mode: String,
    pub permission: String,
    pub status: String,
    pub revision: i64,
}

/// One chat's queue as other pages show it: never the words. No `Debug`: the title is not for logs.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueCount {
    pub conversation_id: String,
    /// The chat list holds only the newest chats.
    pub title: String,
    pub waiting: i64,
    pub paused: bool,
}

/// The turn opened for an item, with the words that go in it.
#[derive(Debug, Serialize)]
pub struct QueueSent {
    #[serde(flatten)]
    pub turn: TurnStarted,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub items: Vec<QueueItem>,
    pub paused: bool,
    pub pause_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewQueued {
    pub conversation_id: String,
    pub text: String,
    pub model_choice_id: String,
    pub model_label: String,
    pub is_local: bool,
    #[serde(default)]
    pub is_raw: bool,
    pub mode: String,
    pub permission: String,
}

/// Why the screen may hold a queue; the others are core's own.
const SCREEN_REASONS: &[&str] = &[
    "user",
    "turn_failed",
    "user_stopped",
    "route_unavailable",
    "needs_compaction",
    "not_sent",
];

fn level(caution: CautionLevel) -> &'static str {
    match caution {
        CautionLevel::AskAlways => "ask_always",
        CautionLevel::Balanced => "balanced",
        CautionLevel::AllowListed => "allowed_folders",
    }
}

/// Higher asks less.
fn looseness(level: &str) -> u8 {
    match level {
        "ask_always" => 0,
        "balanced" => 1,
        _ => 2,
    }
}

fn check_text(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() {
        return Err(StoreError::InvalidRecord);
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(StoreError::QueueTextTooLong);
    }
    Ok(text)
}

impl Store {
    pub fn queue(&self, conversation_id: &str) -> Result<Queue> {
        let mut stmt = self.conn.prepare(
            "SELECT id, text, model_choice_id, model_label, is_local, caution_level, mode, \
             permission, status, revision, is_raw FROM prompt_queue WHERE owner_kind = 'chat' \
             AND owner_id = ?1 AND status IN ('queued', 'sending') \
             ORDER BY status = 'queued', position",
        )?;
        let items = stmt.query_map([conversation_id], |r| {
            Ok(QueueItem {
                item_id: r.get(0)?,
                text: r.get(1)?,
                model_choice_id: r.get(2)?,
                model_label: r.get(3)?,
                is_local: r.get(4)?,
                caution_level: r.get(5)?,
                mode: r.get(6)?,
                permission: r.get(7)?,
                status: r.get(8)?,
                revision: r.get(9)?,
                is_raw: r.get(10)?,
            })
        })?;
        let items = items.collect::<rusqlite::Result<_>>()?;
        let sql = "SELECT pause_reason FROM queue_state WHERE owner_kind = 'chat' \
                   AND owner_id = ?1 AND paused = 1";
        let held: Option<Option<String>> = self
            .conn
            .query_row(sql, [conversation_id], |r| r.get(0))
            .optional()?;
        Ok(Queue {
            items,
            paused: held.is_some(),
            pause_reason: held.flatten(),
        })
    }

    /// Every chat with waiting items, opened on screen or not (FR-QUEUE-07).
    pub fn queue_counts(&self) -> Result<Vec<QueueCount>> {
        let mut stmt = self.conn.prepare(
            "SELECT q.owner_id, count(*), coalesce(s.paused, 0), c.title FROM prompt_queue q \
             JOIN conversations c ON c.id = q.owner_id \
             LEFT JOIN queue_state s USING (owner_kind, owner_id) \
             WHERE q.owner_kind = 'chat' AND q.status = 'queued' GROUP BY q.owner_id \
             ORDER BY c.updated_at DESC",
        )?;
        let counts = stmt.query_map([], |r| {
            Ok(QueueCount {
                conversation_id: r.get(0)?,
                waiting: r.get(1)?,
                paused: r.get(2)?,
                title: r.get(3)?,
            })
        })?;
        Ok(counts.collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps the message with the terms of this moment. `caution` is core's own, never the screen's.
    pub fn queue_add(&self, new: &NewQueued, caution: CautionLevel) -> Result<String> {
        let chat = new.conversation_id.as_str();
        check_id(chat)?;
        let text = check_text(&new.text)?;
        // The screen offers no other way of working and no other permission yet.
        let is_offered = matches!(new.mode.as_str(), "chat" | "agent") && new.permission == "ask";
        let is_named = [&new.model_choice_id, &new.model_label]
            .iter()
            .all(|s| !s.is_empty() && s.chars().count() <= MAX_MODEL_CHARS);
        if !is_offered || !is_named {
            return Err(StoreError::InvalidRecord);
        }
        let tx = self.conn.unchecked_transaction()?;
        let sql = "SELECT count(*) FROM prompt_queue WHERE owner_kind = 'chat' AND owner_id = ?1 \
                   AND status IN ('queued', 'sending')";
        if tx.query_row(sql, [chat], |r| r.get::<_, i64>(0))? >= MAX_QUEUED {
            return Err(StoreError::QueueFull);
        }
        let sql = "SELECT EXISTS (SELECT 1 FROM conversations WHERE id = ?1)";
        if !tx.query_row(sql, [chat], |r| r.get::<_, bool>(0))? {
            return Err(StoreError::InvalidRecord);
        }
        let id = new_id();
        tx.execute(
            "INSERT INTO prompt_queue (id, owner_kind, owner_id, position, text, model_choice_id, \
             model_label, is_local, caution_level, mode, permission, created_at, updated_at, is_raw) \
             SELECT ?1, 'chat', ?2, coalesce(max(position), 0) + 1, ?3, ?4, ?5, ?6, ?7, ?8, ?9, \
             ?10, ?10, ?11 FROM prompt_queue WHERE owner_kind = 'chat' AND owner_id = ?2",
            params![
                id,
                chat,
                text,
                new.model_choice_id,
                new.model_label,
                new.is_local,
                level(caution),
                new.mode,
                new.permission,
                now_ms(),
                new.is_raw
            ],
        )?;
        // The turn it was to wait for may have ended badly between the key press and now.
        let sql = "SELECT status FROM turns WHERE conversation_id = ?1 \
                   ORDER BY started_at DESC, rowid DESC LIMIT 1";
        let last: Option<String> = tx.query_row(sql, [chat], |r| r.get(0)).optional()?;
        match last.as_deref() {
            Some("error") => self.hold(chat, "turn_failed", false)?,
            Some("cancelled") => self.hold(chat, "user_stopped", false)?,
            _ => {}
        }
        tx.commit()?;
        Ok(id)
    }

    /// A waiting item of this chat; one being sent cannot be changed.
    fn waiting(&self, item_id: &str) -> Result<String> {
        check_id(item_id)?;
        let sql = "SELECT owner_id, status FROM prompt_queue WHERE id = ?1 AND owner_kind = 'chat'";
        let found: Option<(String, String)> = self
            .conn
            .query_row(sql, [item_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        match found {
            Some((chat, status)) if status == "queued" => Ok(chat),
            Some((_, status)) if status == "sending" => Err(StoreError::QueueItemLocked),
            _ => Err(StoreError::InvalidRecord),
        }
    }

    pub fn queue_update(&self, item_id: &str, text: &str, expected_revision: i64) -> Result<()> {
        self.waiting(item_id)?;
        let text = check_text(text)?;
        let changed = self.conn.execute(
            "UPDATE prompt_queue SET text = ?2, updated_at = ?4, revision = revision + 1 \
             WHERE id = ?1 AND revision = ?3",
            params![item_id, text, expected_revision, now_ms()],
        )?;
        (changed == 1)
            .then_some(())
            .ok_or(StoreError::InvalidRecord)
    }

    pub fn queue_remove(&self, item_id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let chat = self.waiting(item_id)?;
        tx.execute(
            "UPDATE prompt_queue SET status = 'cancelled', updated_at = ?2 WHERE id = ?1",
            params![item_id, now_ms()],
        )?;
        // An emptied queue holds nothing back from what is queued next.
        tx.execute(
            "DELETE FROM queue_state WHERE owner_kind = 'chat' AND owner_id = ?1 AND NOT EXISTS \
             (SELECT 1 FROM prompt_queue WHERE owner_kind = 'chat' AND owner_id = ?1 \
              AND status = 'queued')",
            [&chat],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The whole new order of the waiting items.
    pub fn queue_reorder(&self, conversation_id: &str, item_ids: &[String]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let now = self.queue(conversation_id)?.items;
        let is_locked = |id: &String| {
            now.iter()
                .any(|i| i.status == "sending" && &i.item_id == id)
        };
        if item_ids.iter().any(is_locked) {
            return Err(StoreError::QueueItemLocked);
        }
        let mut waiting: Vec<&str> = now
            .iter()
            .filter(|i| i.status == "queued")
            .map(|i| i.item_id.as_str())
            .collect();
        let mut wanted: Vec<&str> = item_ids.iter().map(String::as_str).collect();
        waiting.sort_unstable();
        wanted.sort_unstable();
        if waiting != wanted {
            return Err(StoreError::InvalidRecord);
        }
        // Out of the way first: two waiting items never share a place.
        tx.execute(
            "UPDATE prompt_queue SET position = -position WHERE owner_kind = 'chat' \
             AND owner_id = ?1 AND status = 'queued'",
            [conversation_id],
        )?;
        for (at, id) in item_ids.iter().enumerate() {
            tx.execute(
                "UPDATE prompt_queue SET position = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, at as i64 + 1, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// `is_forced`: also over the reason it is already held for.
    fn hold(&self, conversation_id: &str, reason: &str, is_forced: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO queue_state (owner_kind, owner_id, paused, pause_reason, updated_at) \
             SELECT 'chat', ?1, 1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM prompt_queue \
             WHERE owner_kind = 'chat' AND owner_id = ?1 AND status = 'queued') \
             ON CONFLICT (owner_kind, owner_id) DO UPDATE SET paused = 1, \
             pause_reason = excluded.pause_reason, updated_at = excluded.updated_at \
             WHERE queue_state.paused = 0 OR ?4",
            params![conversation_id, reason, now_ms(), is_forced],
        )?;
        Ok(())
    }

    /// The screen's hold: the stop button, its pause button, or what only it can see.
    pub fn queue_pause(&self, conversation_id: &str, reason: &str) -> Result<()> {
        if !SCREEN_REASONS.contains(&reason) {
            return Err(StoreError::InvalidRecord);
        }
        // What the user did says more than how the turn then ended.
        let is_forced = matches!(reason, "user" | "user_stopped");
        self.hold(conversation_id, reason, is_forced)
    }

    pub fn queue_resume(&self, conversation_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM queue_state WHERE owner_kind = 'chat' AND owner_id = ?1",
            [conversation_id],
        )?;
        Ok(())
    }

    /// The emergency stop: every queue is held (FR-QUEUE-04).
    pub fn queue_hold_all(&self) -> Result<()> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT owner_id FROM prompt_queue WHERE owner_kind = 'chat' \
             AND status = 'queued'",
        )?;
        let chats = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for chat in chats.collect::<rusqlite::Result<Vec<_>>>()? {
            self.hold(&chat, "emergency_stop", true)?;
        }
        Ok(())
    }

    /// Opens the turn of the first waiting item and marks it `sending`, both or neither, so it can
    /// never be sent twice. What is sent is the stored text. An item whose terms no longer hold
    /// stays, and its queue is held.
    pub fn queue_send(&self, item_id: &str, caution: CautionLevel) -> Result<QueueSent> {
        let tx = self.conn.unchecked_transaction()?;
        let chat = self.waiting(item_id)?;
        let queue = self.queue(&chat)?;
        let sql =
            "SELECT EXISTS (SELECT 1 FROM turns WHERE conversation_id = ?1 AND status = 'running')";
        let is_busy: bool = tx.query_row(sql, [&chat], |r| r.get(0))?;
        let head = &queue.items[0];
        if queue.paused || is_busy || head.item_id != item_id {
            return Err(StoreError::QueueHeld);
        }
        let connection = head.model_choice_id.split('\n').next().unwrap_or_default();
        let sql = "SELECT EXISTS (SELECT 1 FROM connections WHERE id = ?1 \
                   AND status_checked_at IS NOT NULL)";
        let is_connected: bool = tx.query_row(sql, [connection], |r| r.get(0))?;
        let is_looser = looseness(level(caution)) > looseness(&head.caution_level);
        let why = if !is_connected {
            Some("route_unavailable")
        } else if is_looser || head.permission != "ask" || head.mode == "loop" {
            Some("permission_changed")
        } else {
            None
        };
        if let Some(why) = why {
            self.hold(&chat, why, false)?;
            tx.commit()?;
            return Err(StoreError::QueueHeld);
        }
        let content = json!([{ "type": "text", "text": head.text }]).to_string();
        let turn = match head.mode.as_str() {
            "agent" => self.open_planning_turn(&chat, &content)?,
            _ => self.open_turn(&chat, &content)?,
        };
        tx.execute(
            "UPDATE prompt_queue SET status = 'sending', turn_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![item_id, turn.turn_id, now_ms()],
        )?;
        tx.commit()?;
        let text = head.text.clone();
        Ok(QueueSent { turn, text })
    }

    /// At start (FR-QUEUE-05): nothing is sent until the user says so. An item whose turn had begun
    /// is in its chat already, so it is not queued again, and the user is told.
    pub(super) fn recover_queue(&self, interrupted: &[String]) -> Result<()> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT owner_id FROM prompt_queue WHERE owner_kind = 'chat' AND status = 'queued'",
        )?;
        let waiting = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for chat in waiting.collect::<rusqlite::Result<Vec<_>>>()? {
            self.hold(&chat, "app_restarted", true)?;
        }
        for chat in interrupted {
            self.conn.execute(
                "INSERT INTO queue_state (owner_kind, owner_id, paused, pause_reason, updated_at) \
                 VALUES ('chat', ?1, 1, 'send_interrupted', ?2) ON CONFLICT (owner_kind, owner_id) \
                 DO UPDATE SET paused = 1, pause_reason = excluded.pause_reason",
                params![chat, now_ms()],
            )?;
        }
        Ok(())
    }

    /// The chats with an item whose turn is still open.
    pub(super) fn sending_chats(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT owner_id FROM prompt_queue WHERE owner_kind = 'chat' AND status = 'sending'",
        )?;
        let chats = stmt.query_map([], |r| r.get(0))?;
        Ok(chats.collect::<rusqlite::Result<_>>()?)
    }
}
