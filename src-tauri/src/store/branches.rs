//! Answers made again (FR-CTX-13). Each is a turn of its own beside the first one; which of them the
//! chat goes on from is decided here.
use super::chat::{check_id, turn_running};
use super::{Result, Store, StoreError, TurnStarted};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

/// Where a question stands among those of the same place in the chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    /// From 1.
    pub index: i64,
    pub count: i64,
    pub previous_id: Option<String>,
    pub next_id: Option<String>,
}

/// Of the chat `?1`: `members` are the questions with a branch, those whose turn gave nothing left out;
/// `hidden` is every message the chat does not go through. A row counts only when it joins two questions
/// of the same place, so one from a file can hide nothing else. `UNION`, as a file can hold a circle.
pub(super) const BRANCHES: &str = "WITH RECURSIVE pairs (id, first_id, seq) AS ( \
     SELECT m.id, f.id, b.chosen_seq FROM messages m \
       JOIN message_branches b ON b.message_id = m.id JOIN messages f ON f.id = b.branch_of \
       WHERE m.conversation_id = ?1 AND f.conversation_id = ?1 AND m.role = 'user' AND f.role = 'user' \
       AND m.parent_id IS f.parent_id AND NOT EXISTS ( \
         SELECT 1 FROM message_branches o WHERE o.message_id = f.id AND o.branch_of <> f.id)), \
     grouped (id, first_id, seq) AS ( \
       SELECT id, first_id, seq FROM pairs UNION ALL \
       SELECT DISTINCT first_id, first_id, 0 FROM pairs p \
         WHERE NOT EXISTS (SELECT 1 FROM pairs o WHERE o.id = p.first_id)), \
     members (id, first_id, seq) AS ( \
       SELECT id, first_id, seq FROM grouped g WHERE id = first_id OR EXISTS ( \
         SELECT 1 FROM turns t WHERE t.user_message_id = g.id AND t.status = 'running') OR EXISTS ( \
         SELECT 1 FROM messages a, json_each(a.content_json) b \
         WHERE a.parent_id = g.id AND a.role = 'assistant' AND (b.value ->> 'type' = 'tool_use' \
           OR b.value ->> 'type' = 'text' AND trim(b.value ->> 'text') <> ''))), \
     shown (id) AS (SELECT id FROM ( \
       SELECT id, row_number() OVER (PARTITION BY first_id ORDER BY seq DESC, id) AS place FROM members) \
       WHERE place = 1), \
     hidden (id) AS ( \
       SELECT id FROM grouped WHERE id NOT IN (SELECT id FROM shown) \
       UNION SELECT m.id FROM messages m JOIN hidden h ON m.parent_id = h.id \
         WHERE +m.conversation_id = ?1) ";

impl Store {
    /// By question, for the ones with more than one answer.
    pub(super) fn branches(&self, conversation_id: &str) -> Result<HashMap<String, Branch>> {
        let sql = format!(
            "{BRANCHES} SELECT * FROM ( \
               SELECT m.id, row_number() OVER place, count(*) OVER (PARTITION BY first_id) AS total, \
               lag(m.id) OVER place, lead(m.id) OVER place \
               FROM members JOIN messages m ON m.id = members.id \
               WINDOW place AS (PARTITION BY first_id ORDER BY m.created_at, m.rowid)) \
             WHERE total > 1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([conversation_id], |r| {
            let branch = Branch {
                index: r.get(1)?,
                count: r.get(2)?,
                previous_id: r.get(3)?,
                next_id: r.get(4)?,
            };
            Ok((r.get(0)?, branch))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Asks a question of the chat again, in a turn beside the ones it has. Not a plan's: a plan is
    /// revised, and an approved one is worked on once.
    pub fn regenerate(&self, conversation_id: &str, question_id: &str) -> Result<TurnStarted> {
        check_id(conversation_id)?;
        let tx = self.conn.unchecked_transaction()?;
        let sql = format!(
            "{BRANCHES} SELECT m.parent_id, m.content_json, \
             coalesce((SELECT first_id FROM grouped g WHERE g.id = m.id), m.id) FROM messages m \
             WHERE m.id = ?2 AND m.conversation_id = ?1 AND m.role = 'user' \
             AND m.id NOT IN (SELECT id FROM hidden) \
             AND NOT EXISTS (SELECT 1 FROM turns t \
               JOIN plan_docs p ON t.id IN (p.turn_id, p.run_turn_id) WHERE t.user_message_id = m.id)"
        );
        let found: Option<(Option<String>, String, String)> = tx
            .query_row(&sql, [conversation_id, question_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let (parent, content, first) = found.ok_or(StoreError::InvalidRecord)?;
        // An answer still arriving would lose its place in the chat.
        if turn_running(&tx, conversation_id)? {
            return Err(StoreError::InvalidRecord);
        }
        let turn = self.open_turn_after(conversation_id, parent.as_deref(), &content)?;
        self.choose(&turn.message_id, &first)?;
        tx.commit()?;
        Ok(turn)
    }

    /// The chat goes on from this branch, with everything that followed it.
    pub fn switch_branch(&self, conversation_id: &str, question_id: &str) -> Result<()> {
        check_id(conversation_id)?;
        let tx = self.conn.unchecked_transaction()?;
        let sql = format!("{BRANCHES} SELECT first_id FROM members WHERE id = ?2");
        let first: Option<String> = tx
            .query_row(&sql, [conversation_id, question_id], |r| r.get(0))
            .optional()?;
        let first = first.ok_or(StoreError::InvalidRecord)?;
        if turn_running(&tx, conversation_id)? {
            return Err(StoreError::InvalidRecord);
        }
        self.choose(question_id, &first)?;
        tx.commit()?;
        Ok(())
    }

    /// Numbers the group anew, in the order they were chosen: no number from a file can stay on top.
    fn choose(&self, question_id: &str, first: &str) -> Result<()> {
        // Only a file could say that the first of a group stands beside another question.
        self.conn.execute(
            "DELETE FROM message_branches WHERE message_id = ?1 AND branch_of <> ?1",
            [first],
        )?;
        self.conn.execute(
            // Ranked in one go: counting the rows while they change would mix old numbers with new ones.
            "UPDATE message_branches SET chosen_seq = ranked.place FROM ( \
               SELECT message_id AS id, row_number() OVER (ORDER BY chosen_seq, message_id) AS place \
               FROM message_branches WHERE branch_of = ?1) AS ranked \
             WHERE message_id = ranked.id",
            [first],
        )?;
        self.conn.execute(
            "INSERT INTO message_branches (message_id, branch_of, chosen_seq) \
             SELECT ?1, ?2, count(*) + 1 FROM message_branches WHERE branch_of = ?2 \
             ON CONFLICT (message_id) DO UPDATE \
             SET branch_of = excluded.branch_of, chosen_seq = excluded.chosen_seq",
            params![question_id, first],
        )?;
        Ok(())
    }
}
