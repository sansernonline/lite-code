//! What the chat page reads and writes (FR-CTX-15). The web view is not trusted: every id, size and
//! shape is checked here, and only canonical blocks are stored.
use super::brain::BrainAnswer;
use super::branches::{Branch, BRANCHES};
use super::compactions::TurnCompaction;
use super::raw_log::new_id;
use super::working_context::ClosestCut;
use super::{now_ms, NewMessage, Result, Store, StoreError};
use crate::keychain::redact;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const MAX_CONTENT_BYTES: usize = 4 * 1024 * 1024;
const MAX_TITLE_CHARS: usize = 200;
const MAX_LABEL_CHARS: usize = 200;
/// The workspace of chats that belong to no project (DATA-DICTIONARY 4.4.2).
const DEFAULT_WORKSPACE: &str = "แชตอื่น";
// simple: the newest ones only; paging when someone has more.
const MAX_CONVERSATIONS: u32 = 200;
const MAX_MESSAGES: u32 = 1000;
const NOT_RUN: &str = "แอปปิดก่อนคำสั่งเครื่องมือนี้ได้ทำงาน จึงไม่ได้ทำ";
const MAY_HAVE_RUN: &str = "แอปปิดระหว่างที่เครื่องมือกำลังทำงาน — อาจทำไปแล้ว ให้ตรวจก่อนสั่งซ้ำ";
/// What a tool message may say it came from.
const TOOL_ORIGINS: [&str; 3] = ["tool_result", "file_content", "web_content"];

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

#[derive(Debug, Clone, PartialEq, Serialize)]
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
    /// Of a question with more than one answer.
    pub branch: Option<Branch>,
    /// Of a question that was sent with a summary of the oldest messages.
    pub compaction: Option<TurnCompaction>,
    /// What the model was given in place of a question the user let Mini Brain adjust.
    pub sent_text: Option<String>,
    /// Of an answer that is a fact from memory, for which no other model was asked.
    pub brain_answer: Option<BrainAnswer>,
    /// Of a question whose turn was left out, until the user brought it back for good (FR-CTX-18).
    pub is_restored: bool,
    /// Of a question that went without some of the turns before it.
    pub has_cut: bool,
    /// Of a question that went without the turn closest to it.
    pub closest_cut: Option<ClosestCut>,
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
    ToolResult {
        call_id: String,
        content: Vec<ResultPart>,
        /// Every result stored from now on has one; a row without is from before.
        state: Option<ResultState>,
        page: Option<String>,
    },
    /// A file the user attached; its content is in `attachments` (FR-CTX-09).
    Attachment {
        attachment_id: String,
        name: String,
        mime: String,
        tokens: u32,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum ResultState {
    Done,
    Refused,
    Failed,
    /// It may have run: nobody knows.
    Unknown,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[allow(dead_code)]
enum ResultPart {
    Text { text: String },
}

/// What the text blocks of a stored message say.
pub(super) fn text_of(content_json: &str) -> Result<String> {
    let text = |block| match block {
        Block::Text { text, .. } => Some(text),
        _ => None,
    };
    Ok(blocks(content_json)?.into_iter().filter_map(text).collect())
}

fn is_result(block: &Block) -> bool {
    matches!(block, Block::ToolResult { .. })
}

fn attachment_of(block: &Block) -> Option<&str> {
    match block {
        Block::Attachment { attachment_id, .. } => Some(attachment_id),
        _ => None,
    }
}

/// A result lives in a tool message and nowhere else, so it is never the user's or the model's words.
fn is_well_placed(role: &str, origin: &str, blocks: &[Block]) -> bool {
    match role {
        "tool" => {
            TOOL_ORIGINS.contains(&origin) && !blocks.is_empty() && blocks.iter().all(is_result)
        }
        "user" => origin == "user" && !blocks.iter().any(is_result),
        "assistant" => {
            origin == "model"
                && !blocks
                    .iter()
                    .any(|b| is_result(b) || attachment_of(b).is_some())
        }
        _ => false,
    }
}

fn blocks(content_json: &str) -> Result<Vec<Block>> {
    if content_json.len() > MAX_CONTENT_BYTES {
        return Err(StoreError::InvalidRecord);
    }
    serde_json::from_str(content_json).map_err(|_| StoreError::InvalidRecord)
}

/// An imported message has to be one the app could have written: the user's own, a model's answer or
/// a tool's result marked as data, in canonical blocks. A file cannot add a system message, or words
/// of the user's that are a tool's.
pub(super) fn check_imported(
    role: &str,
    origin: &str,
    content_json: &str,
    model_label: &str,
) -> Result<()> {
    // No size limit here: the archive's line limit bounds it, and a long message must come back.
    let blocks =
        serde_json::from_str::<Vec<Block>>(content_json).map_err(|_| StoreError::InvalidArchive)?;
    let is_ours = is_well_placed(role, origin, &blocks);
    (is_ours && model_label.chars().count() <= MAX_LABEL_CHARS)
        .then_some(())
        .ok_or(StoreError::InvalidArchive)
}

// A turn, from its question down. `UNION`: a file can hold a message that is its own parent. The `+`
// keeps SQLite from the index on the chat, which would read all of it again at every step.
pub(super) const CALLS_OF_TURN: &str =
    "WITH RECURSIVE chain (id, content_json, created_at, seq) AS ( \
         SELECT id, content_json, created_at, rowid FROM messages WHERE id = ?1 AND role = 'user' \
         UNION \
         SELECT m.id, m.content_json, m.created_at, m.rowid FROM messages m JOIN chain c \
         ON m.parent_id = c.id WHERE +m.conversation_id = ?2 AND m.role IN ('assistant', 'tool')) \
         SELECT id, content_json, created_at FROM chain ORDER BY seq";
pub(super) const END_OF_TURN: &str = "WITH RECURSIVE chain (id, role, status, seq) AS ( \
         SELECT id, role, status, rowid FROM messages WHERE id = ?1 \
         UNION \
         SELECT m.id, m.role, m.status, m.rowid FROM messages m JOIN chain c ON m.parent_id = c.id \
         WHERE +m.conversation_id = ?2 AND m.role IN ('assistant', 'tool')) \
         SELECT id, role, status FROM chain ORDER BY seq DESC LIMIT 1";

/// Whether this machine knows which of the open calls had begun to run.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Interrupted {
    Here,
    InAnArchive,
}

/// What a crash, a closed window or a copy taken mid-answer cut off is over.
pub(super) fn end_interrupted(conn: &Connection, how: Interrupted) -> Result<()> {
    conn.execute(
        "UPDATE messages SET status = 'partial' WHERE status = 'streaming'",
        [],
    )?;
    answer_open_calls(conn, how)?;
    conn.execute(
        "UPDATE turns SET status = 'error', error_code = 'interrupted', ended_at = ?1 \
         WHERE status = 'running'",
        [now_ms()],
    )?;
    Ok(())
}

/// Every call of an unfinished turn gets a result, so the chat can be sent again and nothing is
/// run a second time by mistake.
fn answer_open_calls(conn: &Connection, how: Interrupted) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT conversation_id, user_message_id FROM turns WHERE status = 'running'",
    )?;
    let turns = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    for turn in turns.collect::<rusqlite::Result<Vec<(String, String)>>>()? {
        answer_calls_of(conn, &turn.0, &turn.1, how)?;
    }
    conn.execute("DELETE FROM started_calls", [])?;
    Ok(())
}

fn answer_calls_of(
    conn: &Connection,
    conversation_id: &str,
    question: &str,
    how: Interrupted,
) -> Result<()> {
    let mut stmt = conn.prepare(CALLS_OF_TURN)?;
    let rows = stmt.query_map([question, conversation_id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    let (mut calls, mut answered) = (Vec::new(), HashSet::new());
    let mut end: Option<(String, i64)> = None;
    for row in rows {
        let (id, content, at): (String, String, i64) = row?;
        for block in serde_json::from_str::<Vec<Block>>(&content).unwrap_or_default() {
            match block {
                Block::ToolUse { call_id, .. } => calls.push(call_id),
                Block::ToolResult { call_id, .. } => _ = answered.insert(call_id),
                _ => {}
            }
        }
        end = Some((id, at));
    }
    let Some((mut parent, at)) = end else {
        return Ok(());
    };
    for call_id in calls.into_iter().filter(|c| !answered.contains(c)) {
        let sql = "SELECT EXISTS (SELECT 1 FROM started_calls WHERE conversation_id = ?1 AND call_id = ?2)";
        let has_started = conn.query_row(sql, [conversation_id, &call_id], |r| r.get(0))?;
        let (text, state) = match has_started || how == Interrupted::InAnArchive {
            true => (MAY_HAVE_RUN, "unknown"),
            false => (NOT_RUN, "refused"),
        };
        let content = json!([{ "type": "tool_result", "callId": call_id, "state": state,
            "content": [{ "type": "text", "text": text }] }]);
        let id = new_id();
        // The time of what it follows: it stays there even if the chat went on.
        conn.execute(
            "INSERT INTO messages (id, conversation_id, parent_id, role, origin, content_json, \
             status, created_at) VALUES (?1, ?2, ?3, 'tool', 'tool_result', ?4, 'complete', ?5)",
            params![id, conversation_id, parent, content.to_string(), at],
        )?;
        parent = id;
    }
    Ok(())
}

/// Only the form the app writes.
pub(super) fn check_id(id: &str) -> Result<()> {
    Uuid::parse_str(id)
        .is_ok_and(|parsed| parsed.to_string() == id)
        .then_some(())
        .ok_or(StoreError::InvalidRecord)
}

/// A message and the one it answers.
fn read_message(r: &Row) -> rusqlite::Result<(ChatMessage, Option<String>)> {
    let message = ChatMessage {
        id: r.get(0)?,
        role: r.get(1)?,
        origin: r.get(2)?,
        content_json: r.get(3)?,
        status: r.get(4)?,
        created_at: r.get(5)?,
        model_label: r.get(6)?,
        turn_status: None,
        error_code: None,
        usage: None,
        branch: None,
        compaction: None,
        sent_text: None,
        brain_answer: None,
        is_restored: false,
        has_cut: false,
        closest_cut: None,
    };
    Ok((message, r.get(7)?))
}

/// A turn's outcome and the figures of all its requests; a figure one of them lacks is unknown.
#[derive(Clone)]
struct TurnOutcome {
    status: String,
    error_code: Option<String>,
    usage: Option<MessageUsage>,
}

/// `Store::save_answer` inside the caller's transaction.
pub(super) fn write_answer(
    tx: &Connection,
    turn_id: &str,
    content_json: &str,
    status: &str,
    model_label: &str,
) -> Result<()> {
    let (conversation_id, question, turn_status) = turn_of(tx, turn_id)?;
    let (end, role, _) = end_of_turn(tx, &conversation_id, &question)?;
    match role.as_str() {
        // The trigger refuses a row that is no longer streaming.
        "assistant" => tx.execute(
            "UPDATE messages SET content_json = ?2, status = ?3, model_label = ?4 WHERE id = ?1",
            params![end, content_json, status, redact(model_label)],
        )?,
        // A first answer for a turn that is over would be a second one, or a late one.
        "user" if turn_status != "running" => return Err(StoreError::InvalidRecord),
        _ => tx.execute(
            "INSERT INTO messages (id, conversation_id, parent_id, role, origin, content_json, \
             status, model_label, created_at) \
             VALUES (?1, ?2, ?3, 'assistant', 'model', ?4, ?5, ?6, ?7)",
            params![
                new_id(),
                conversation_id,
                end,
                content_json,
                status,
                redact(model_label),
                now_ms()
            ],
        )?,
    };
    let calls_tools = blocks(content_json)?
        .iter()
        .any(|b| matches!(b, Block::ToolUse { .. }));
    if status != "streaming" && !calls_tools {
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
    Ok(())
}

const TURN_OUTCOMES: &str = "SELECT t.user_message_id, t.status, t.error_code, count(u.id), \
     CASE WHEN count(u.tokens_in) = count(u.id) THEN sum(u.tokens_in) END, \
     CASE WHEN count(u.tokens_out) = count(u.id) THEN sum(u.tokens_out) END, \
     max(u.estimated), \
     CASE WHEN count(u.cost_usd_micros) = count(u.id) THEN sum(u.cost_usd_micros) END, \
     (SELECT ttft_ms FROM usage_records WHERE turn_id = t.id AND kind NOT IN ('brain', 'summary') \
       ORDER BY rowid LIMIT 1), \
     sum(u.total_ms) \
     FROM turns t LEFT JOIN usage_records u ON u.turn_id = t.id AND u.kind NOT IN ('brain', 'summary') \
     WHERE t.conversation_id = ?1 GROUP BY t.id";

fn read_outcome(r: &Row) -> rusqlite::Result<(String, TurnOutcome)> {
    let usage = match r.get::<_, i64>(3)? {
        0 => None,
        _ => Some(MessageUsage {
            tokens_in: r.get(4)?,
            tokens_out: r.get(5)?,
            estimated: r.get(6)?,
            cost_usd_micros: r.get(7)?,
            ttft_ms: r.get(8)?,
            total_ms: r.get(9)?,
        }),
    };
    let outcome = TurnOutcome {
        status: r.get(1)?,
        error_code: r.get(2)?,
        usage,
    };
    Ok((r.get(0)?, outcome))
}

/// Gives each answer its turn's outcome, and the turn's last answer its figures. A turn's messages
/// hang from its question one after the other.
fn with_outcomes(
    rows: Vec<(ChatMessage, Option<String>)>,
    turns: &HashMap<String, TurnOutcome>,
) -> Vec<ChatMessage> {
    let mut question_of: HashMap<String, String> = HashMap::new();
    let mut last_answer: HashMap<String, usize> = HashMap::new();
    let mut messages = Vec::with_capacity(rows.len());
    for (mut message, parent) in rows {
        let question = match message.role.as_str() {
            "user" => Some(message.id.clone()),
            // Its parent is the question itself, or a message already traced to it.
            _ => parent.map(|p| question_of.get(&p).cloned().unwrap_or(p)),
        };
        if let Some(question) = question {
            question_of.insert(message.id.clone(), question.clone());
            let turn = turns.get(&question);
            if let Some(turn) = turn.filter(|_| message.role == "assistant") {
                message.turn_status = Some(turn.status.clone());
                message.error_code = turn.error_code.clone();
                last_answer.insert(question, messages.len());
            }
        }
        messages.push(message);
    }
    for (question, at) in last_answer {
        messages[at].usage = turns[&question].usage.clone();
    }
    messages
}

/// The newest message of the turn that `question` opened: its id, role and status.
pub(super) fn end_of_turn(
    conn: &Connection,
    conversation_id: &str,
    question: &str,
) -> Result<(String, String, String)> {
    let end = conn.query_row(END_OF_TURN, [question, conversation_id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    Ok(end)
}

/// An answer of the chat is still arriving.
pub(super) fn turn_running(conn: &Connection, conversation_id: &str) -> Result<bool> {
    let sql =
        "SELECT EXISTS (SELECT 1 FROM turns WHERE conversation_id = ?1 AND status = 'running')";
    Ok(conn.query_row(sql, [conversation_id], |r| r.get(0))?)
}

/// The turn's conversation, question and status.
pub(super) fn turn_of(conn: &Connection, turn_id: &str) -> Result<(String, String, String)> {
    let sql = "SELECT conversation_id, user_message_id, status FROM turns WHERE id = ?1";
    conn.query_row(sql, [turn_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or(StoreError::InvalidRecord)
}

impl Store {
    pub(crate) fn default_workspace(&self) -> Result<String> {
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

    /// The branches the user chose, oldest first; an answer comes with its turn's outcome and figures.
    pub fn chat_messages(&self, conversation_id: &str) -> Result<Vec<ChatMessage>> {
        check_id(conversation_id)?;
        let mut stmt = self.conn.prepare(&format!(
            "{BRANCHES} \
             SELECT id, role, origin, content_json, status, created_at, model_label, parent_id \
             FROM (SELECT rowid AS place, * FROM messages WHERE conversation_id = ?1 \
                   AND id NOT IN (SELECT id FROM hidden) \
                   ORDER BY created_at DESC, rowid DESC LIMIT ?2) \
             ORDER BY created_at, place",
        ))?;
        let rows = stmt.query_map(params![conversation_id, MAX_MESSAGES], read_message)?;
        let rows = rows.collect::<rusqlite::Result<_>>()?;
        let mut stmt = self.conn.prepare(TURN_OUTCOMES)?;
        let turns = stmt.query_map([conversation_id], read_outcome)?;
        let turns = turns.collect::<rusqlite::Result<_>>()?;
        let mut messages = with_outcomes(rows, &turns);
        let mut branches = self.branches(conversation_id)?;
        let mut compactions = self.turn_compactions(conversation_id)?;
        let mut sent = self.sent_texts(conversation_id)?;
        let mut answered = self.brain_answers(conversation_id)?;
        let restored = self.restored_refs(conversation_id)?;
        let with_cuts = self.questions_with_cuts(conversation_id)?;
        let mut closest = self.closest_cuts(conversation_id)?;
        let mut question = String::new();
        for message in &mut messages {
            message.closest_cut = closest.remove(&message.id);
            message.is_restored = restored.contains(&message.id);
            message.has_cut = with_cuts.contains(&message.id);
            message.branch = branches.remove(&message.id);
            message.compaction = compactions.remove(&message.id);
            message.sent_text = sent.remove(&message.id);
            match message.role.as_str() {
                "user" => question.clone_from(&message.id),
                "assistant" if message.status == "complete" => {
                    message.brain_answer = answered.remove(&question);
                }
                _ => {}
            }
        }
        Ok(messages)
    }

    /// Stores the user's message and opens its turn, both or neither: nothing is sent before this.
    pub fn start_turn(&self, conversation_id: &str, content_json: &str) -> Result<TurnStarted> {
        let tx = self.conn.unchecked_transaction()?;
        let turn = self.open_turn(conversation_id, content_json)?;
        tx.commit()?;
        Ok(turn)
    }

    /// `start_turn` inside the caller's transaction.
    pub(super) fn open_turn(
        &self,
        conversation_id: &str,
        content_json: &str,
    ) -> Result<TurnStarted> {
        check_id(conversation_id)?;
        let sql = format!(
            "{BRANCHES} SELECT id FROM messages WHERE conversation_id = ?1 \
             AND id NOT IN (SELECT id FROM hidden) ORDER BY created_at DESC, rowid DESC LIMIT 1"
        );
        let parent: Option<String> = self
            .conn
            .query_row(&sql, [conversation_id], |r| r.get(0))
            .optional()?;
        self.open_turn_after(conversation_id, parent.as_deref(), content_json)
    }

    /// Inside the caller's transaction; `parent` is a message of the chat.
    pub(super) fn open_turn_after(
        &self,
        conversation_id: &str,
        parent: Option<&str>,
        content_json: &str,
    ) -> Result<TurnStarted> {
        let question = blocks(content_json)?;
        if question.is_empty() || question.iter().any(is_result) {
            return Err(StoreError::InvalidRecord);
        }
        let changed = self.conn.execute(
            "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
            params![conversation_id, now_ms()],
        )?;
        if changed == 0 {
            return Err(StoreError::InvalidRecord);
        }
        let message_id = self.append_message(&NewMessage {
            conversation_id,
            parent_id: parent,
            role: "user",
            origin: "user",
            content_json,
        })?;
        let attached: Vec<&str> = question.iter().filter_map(attachment_of).collect();
        self.take_attachments(conversation_id, &message_id, &attached)?;
        let turn_id = self.begin_turn(conversation_id, &message_id)?;
        Ok(TurnStarted {
            turn_id,
            message_id,
        })
    }

    /// The turn's answer of this round. It may be rewritten while `streaming`; after a tool result
    /// the next one is a new message. A final answer that calls no tool ends the turn, if the trace
    /// has not already.
    pub fn save_answer(
        &self,
        turn_id: &str,
        content_json: &str,
        status: &str,
        model_label: &str,
    ) -> Result<()> {
        check_id(turn_id)?;
        let answer = blocks(content_json)?;
        let is_known = matches!(status, "streaming" | "partial" | "complete" | "error");
        if !is_known
            || answer.iter().any(is_result)
            || model_label.chars().count() > MAX_LABEL_CHARS
        {
            return Err(StoreError::InvalidRecord);
        }
        let tx = self.conn.unchecked_transaction()?;
        write_answer(&tx, turn_id, content_json, status, model_label)?;
        tx.commit()?;
        Ok(())
    }

    /// The result of a call the turn's answer made, as data with its origin.
    pub fn save_tool_result(&self, turn_id: &str, content_json: &str, origin: &str) -> Result<()> {
        check_id(turn_id)?;
        let results = blocks(content_json)?;
        let has_state = results
            .iter()
            .all(|b| matches!(b, Block::ToolResult { state: Some(_), .. }));
        if !has_state || !is_well_placed("tool", origin, &results) {
            return Err(StoreError::InvalidRecord);
        }
        let tx = self.conn.unchecked_transaction()?;
        let (conversation_id, question, _) = turn_of(&tx, turn_id)?;
        let (end, role, status) = end_of_turn(&tx, &conversation_id, &question)?;
        if role == "user" || status == "streaming" {
            return Err(StoreError::InvalidRecord);
        }
        self.append_message(&NewMessage {
            conversation_id: &conversation_id,
            parent_id: Some(&end),
            role: "tool",
            origin,
            content_json,
        })?;
        for block in results {
            if let Block::ToolResult { call_id, .. } = block {
                let sql = "DELETE FROM started_calls WHERE conversation_id = ?1 AND call_id = ?2";
                tx.execute(sql, [&conversation_id, &call_id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// At start, before anything is sent: what a crash or a closed window cut off is over.
    pub fn recover_interrupted(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let interrupted = self.sending_chats()?;
        end_interrupted(&tx, Interrupted::Here)?;
        self.recover_queue(&interrupted)?;
        // Files that were waiting on screen: what showed them is gone.
        tx.execute("DELETE FROM attachments WHERE message_id IS NULL", [])?;
        tx.commit()?;
        Ok(())
    }
}
