use super::chat::check_id;
use super::raw_log::new_id;
use super::{Result, Store, StoreError};
use crate::keychain::redact;
use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MAX_NAME_CHARS: usize = 80;
/// The reason `select.ts` gives for the closest turn; a test there compares the two.
pub(super) const CLOSEST_NO_ROOM: &str =
    "ตรงกับคำถามที่สุด แต่ใส่ไม่พอ: รวมกับรายการที่ส่งแล้วเกิน 12,000 โทเค็น";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContextItem {
    pub item_type: String,
    pub ref_id: Option<String>,
    pub category: String,
    pub tokens: i64,
    pub included: bool,
    pub exclusion_reason: Option<String>,
}

/// An item as the user sees it (FR-CTX-17, FR-CTX-18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextEntry {
    pub item_ref: Option<String>,
    pub item_type: String,
    pub category: String,
    pub tokens: i64,
    /// The start of the question.
    pub name: String,
    pub reason: Option<String>,
    pub is_restored: bool,
}

/// The turn closest to a question that did not fit beside the rest of what went with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosestCut {
    pub item_ref: String,
    /// As in `ContextEntry`.
    pub name: String,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct ContextLists {
    pub sent: Vec<ContextEntry>,
    pub dropped: Vec<ContextEntry>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSum {
    pub category: String,
    pub tokens: i64,
    pub item_count: i64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct RestoredContext {
    pub ledger: Vec<LedgerSum>,
}

fn short_name(question: &str) -> String {
    // Masked before it is cut: half a secret would not be recognised.
    let masked = redact(question);
    masked.trim().chars().take(MAX_NAME_CHARS).collect()
}

fn read_entry(r: &Row) -> rusqlite::Result<(bool, ContextEntry)> {
    let entry = ContextEntry {
        item_ref: r.get(1)?,
        item_type: r.get(2)?,
        category: r.get(3)?,
        tokens: r.get(4)?,
        name: short_name(&r.get::<_, String>(6)?),
        reason: r.get(5)?,
        is_restored: r.get(7)?,
    };
    Ok((r.get(0)?, entry))
}

/// The working context (FR-CTX-15): what one turn sent, rebuilt from the raw log, never written into it.
impl Store {
    /// Replaces the turn's items, so re-running compaction cannot pile up stale rows.
    pub fn save_working_context(&self, turn_id: &str, items: &[ContextItem]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM context_items WHERE turn_id = ?1", [turn_id])?;
        for (position, i) in items.iter().enumerate() {
            tx.execute(
                "INSERT INTO context_items                  (id, turn_id, item_type, ref_id, category, tokens, included, exclusion_reason, position)                  VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![new_id(), turn_id, i.item_type, i.ref_id, i.category, i.tokens, i.included, i.exclusion_reason, position as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The included items of the latest turn, in the order they were sent.
    pub fn working_context(&self, conversation_id: &str) -> Result<Vec<ContextItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT item_type, ref_id, category, tokens, included, exclusion_reason FROM context_items              WHERE included = 1 AND turn_id = (SELECT id FROM turns WHERE conversation_id = ?1              ORDER BY started_at DESC, rowid DESC LIMIT 1) ORDER BY position",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            Ok(ContextItem {
                item_type: r.get(0)?,
                ref_id: r.get(1)?,
                category: r.get(2)?,
                tokens: r.get(3)?,
                included: r.get(4)?,
                exclusion_reason: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `save_working_context` for the web view: of a turn under way, about messages of its own chat.
    pub fn save_context_items(&self, turn_id: &str, mut items: Vec<ContextItem>) -> Result<()> {
        let chat = self.chat_of_running(turn_id)?;
        let ids = self.message_ids(&chat)?;
        for item in &mut items {
            if item.ref_id.as_ref().is_some_and(|id| !ids.contains(id)) {
                return Err(StoreError::InvalidRecord);
            }
            item.exclusion_reason = item.exclusion_reason.as_deref().map(redact);
        }
        self.save_working_context(turn_id, &items)?;
        self.thin_out_older_items(&chat, turn_id)
    }

    pub(super) fn message_ids(&self, chat: &str) -> Result<HashSet<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM messages WHERE conversation_id = ?1")?;
        let ids = stmt.query_map([chat], |r| r.get(0))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    /// Whole lists of every turn would grow with the square of the chat. Of the older turns this leaves what
    /// was brought back, one row that says something was left out, and the whole list of the newest one that
    /// went, which the web view shows (`latestSent`) when the latest is refused. One whose summary alone left
    /// has no ledger.
    fn thin_out_older_items(&self, chat: &str, latest_turn: &str) -> Result<()> {
        self.conn.execute(
            "WITH older (id) AS (SELECT id FROM turns WHERE conversation_id = ?1 AND id <> ?2), \
             went (id) AS (SELECT id FROM turns WHERE id IN (SELECT id FROM older) \
                           AND destination_summary IS NOT NULL \
                           AND id IN (SELECT turn_id FROM context_items WHERE included = 1) \
                           AND id IN (SELECT turn_id FROM context_ledger_entries) \
                           ORDER BY started_at DESC, rowid DESC LIMIT 1) \
             DELETE FROM context_items WHERE turn_id IN (SELECT id FROM older) AND user_restored = 0 \
             AND turn_id NOT IN (SELECT id FROM went) \
             AND rowid NOT IN (SELECT min(rowid) FROM context_items \
               WHERE included = 0 AND turn_id IN (SELECT id FROM older) GROUP BY turn_id)",
            [chat, latest_turn],
        )?;
        Ok(())
    }

    /// What went with a turn's question and what was left out, each in the order of the chat.
    pub fn context_lists(&self, turn_id: &str) -> Result<ContextLists> {
        check_id(turn_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT i.included, i.ref_id, i.item_type, i.category, i.tokens, i.exclusion_reason, \
             coalesce((SELECT b.value ->> 'text' FROM json_each(m.content_json) b \
                       WHERE b.value ->> 'type' = 'text' LIMIT 1), ''), i.user_restored \
             FROM context_items i LEFT JOIN messages m ON m.id = i.ref_id \
             WHERE i.turn_id = ?1 ORDER BY i.position",
        )?;
        let mut lists = ContextLists::default();
        for row in stmt.query_map([turn_id], read_entry)? {
            let (is_sent, entry) = row?;
            if is_sent {
                lists.sent.push(entry);
            } else {
                lists.dropped.push(entry);
            }
        }
        Ok(lists)
    }

    /// "ดึงกลับ": the turn goes with every later question of its chat. Gives the sums of the latest turn with it.
    pub fn restore_context_item(
        &self,
        conversation_id: &str,
        item_ref: &str,
    ) -> Result<RestoredContext> {
        check_id(conversation_id)?;
        check_id(item_ref)?;
        let changed = self.conn.execute(
            "UPDATE context_items SET user_restored = 1 WHERE ref_id = ?2 AND included = 0 \
             AND turn_id IN (SELECT id FROM turns WHERE conversation_id = ?1)",
            [conversation_id, item_ref],
        )?;
        if changed == 0 {
            return Err(StoreError::InvalidRecord);
        }
        let mut stmt = self.conn.prepare(
            "SELECT category, sum(tokens), count(*) FROM context_items \
             WHERE (included = 1 OR user_restored = 1) AND turn_id = (SELECT t.id FROM turns t \
               JOIN context_items c ON c.turn_id = t.id WHERE t.conversation_id = ?1 \
               ORDER BY t.started_at DESC, t.rowid DESC LIMIT 1) GROUP BY category ORDER BY category",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            Ok(LedgerSum {
                category: r.get(0)?,
                tokens: r.get(1)?,
                item_count: r.get(2)?,
            })
        })?;
        Ok(RestoredContext {
            ledger: rows.collect::<rusqlite::Result<_>>()?,
        })
    }

    /// The questions that went without some of the turns before them.
    pub(super) fn questions_with_cuts(&self, conversation_id: &str) -> Result<HashSet<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.user_message_id FROM turns t WHERE t.conversation_id = ?1 AND EXISTS ( \
               SELECT 1 FROM context_items i WHERE i.turn_id = t.id AND i.included = 0)",
        )?;
        let rows = stmt.query_map([conversation_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// By question, the turn closest to it that had no room.
    pub(super) fn closest_cuts(
        &self,
        conversation_id: &str,
    ) -> Result<HashMap<String, ClosestCut>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.user_message_id, i.ref_id, \
             coalesce((SELECT b.value ->> 'text' FROM json_each(m.content_json) b \
                       WHERE b.value ->> 'type' = 'text' LIMIT 1), '') \
             FROM context_items i JOIN turns t ON t.id = i.turn_id JOIN messages m ON m.id = i.ref_id \
             WHERE t.conversation_id = ?1 AND i.included = 0 AND i.exclusion_reason = ?2",
        )?;
        let rows = stmt.query_map([conversation_id, CLOSEST_NO_ROOM], |r| {
            let cut = ClosestCut {
                item_ref: r.get(1)?,
                name: short_name(&r.get::<_, String>(2)?),
            };
            Ok((r.get(0)?, cut))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The questions whose turns the user brought back.
    pub(super) fn restored_refs(&self, conversation_id: &str) -> Result<HashSet<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT i.ref_id FROM context_items i JOIN turns t ON t.id = i.turn_id \
             WHERE t.conversation_id = ?1 AND i.user_restored = 1 AND i.ref_id IS NOT NULL",
        )?;
        let rows = stmt.query_map([conversation_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
