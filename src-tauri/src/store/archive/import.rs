//! The file is hostile until proven otherwise: bounded reads, only known tables and columns, types
//! checked, values bound as parameters, and everything in one transaction.
use super::audit::{audit_row, data_audit, Chain};
use super::read::{read_archive, values};
use super::rows::{exists, free_name, insert};
use super::{columns, Column, ARCHIVE_TABLES, MAX_CONNECTIONS};
use crate::attachments::{MAX_BASE64_BYTES, MAX_BYTES, MAX_TEXT_BYTES};
use crate::brain::{is_local_model, INTENTS, MAX_MODEL_CHARS};
use crate::memory::is_key;
use crate::store::chat::{check_id, check_imported, end_interrupted, Interrupted};
use crate::store::memory::clean;
use crate::store::usage::is_bounded;
use crate::store::{now_ms, ConnectionRow, Limit, Result, Store, StoreError, IMPORTED};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Longer than any field of a connection the app writes.
const MAX_CONNECTION_TEXT_BYTES: usize = 4096;
/// An id or a prompt name of a decision.
const MAX_ID_BYTES: usize = 64;
const MAX_VERSIONS_BYTES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// Adds what is not here yet; what is here stays as it is.
    Merge,
    /// Removes the conversations and connections first. Usage and audit records are append-only
    /// and stay.
    Replace,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: u64,
    /// Left as they were: already here.
    pub skipped: u64,
    /// Audit rows that do not continue this machine's chain, so they were left out.
    pub audit_skipped: u64,
    /// Connections that now need their key entered again.
    pub connections: u64,
}

/// A connection a file holds. `row` is what the caller vets and may correct.
#[derive(Debug, Clone)]
pub struct ImportedConnection {
    /// The one in the file; `row.id` may be renewed.
    pub file_id: String,
    pub row: ConnectionRow,
    pub created_at: i64,
}

struct Importer<'a> {
    conn: &'a Connection,
    columns: Vec<Vec<Column>>,
    /// A digest per row, so the memory is bounded by the row limit and not by what ids hold.
    seen: HashSet<u128>,
    /// Chats that got anything from the file.
    touched: HashSet<String>,
    /// Chats this file brought; only they may get a summary, which speaks for the user's own words.
    new_chats: HashSet<String>,
    /// Questions this file brought; only they may become a branch.
    new_questions: HashSet<String>,
    /// Turns this file brought; only they may get a Mini Brain decision or a plan.
    new_turns: HashSet<String>,
    /// Plans this file brought; only they may get its comments.
    new_plans: HashSet<String>,
    /// Attachments this file brought; only they may get its chunks.
    new_attachments: HashSet<String>,
    new_evals: HashSet<String>,
    /// Connections this file brings, by their id in it; only they may get its prices.
    new_connections: HashMap<String, String>,
    store: &'a Store,
    chain: Chain,
    report: ImportReport,
}

impl Importer<'_> {
    fn row(&mut self, table: &str, row: Map<String, Value>) -> Result<()> {
        let index = ARCHIVE_TABLES
            .iter()
            .position(|t| *t == table)
            .ok_or(StoreError::InvalidArchive)?;
        let columns = &self.columns[index];
        let mut values = values(columns, row)?;
        let key: String = columns
            .iter()
            .zip(&values)
            .filter(|(c, _)| c.is_key)
            .map(|(_, v)| format!("{v:?}"))
            .collect();
        let digest = Sha256::digest(format!("{index}:{key}"));
        let mut short = [0; 16];
        short.copy_from_slice(&digest[..16]);
        if !self.seen.insert(u128::from_le_bytes(short)) {
            return Err(StoreError::InvalidArchive);
        }
        match table {
            "audit_events" => {
                let row = audit_row(&values)?;
                return self.store.follow(self.conn, &mut self.chain, row);
            }
            // Only the ones the caller vetted go in, after the loop.
            "connections" => return Ok(()),
            "workspaces" => self.neutral_workspace(index, &mut values)?,
            "usage_records" | "eval_runs" | "eval_answers"
                if !values.iter().flatten().all(is_bounded) =>
            {
                return Err(StoreError::InvalidArchive);
            }
            "messages" => check_message(columns, &values)?,
            // Only the person here says that an adjusted message need not be shown first.
            "conversations" => drop_value(columns, &mut values, "rewrite_auto"),
            "memory_items" => check_memory(columns, &values)?,
            "attachments" => {
                check_attachment(columns, &values)?;
                keep_name_only(columns, &mut values);
            }
            "turns" => self.drop_missing_compaction(columns, &mut values)?,
            "model_prices" => match self.connection_here(columns, &values) {
                Some(id) => set_text(columns, &mut values, "connection_id", id),
                None => {
                    self.report.skipped += 1;
                    return Ok(());
                }
            },
            // Its turn may not come with it, and nothing is being sent here.
            // One being sent when the file was written is in its chat already.
            "prompt_queue" => {
                drop_value(columns, &mut values, "turn_id");
                if text_of(columns, &values, "status") == Some("sending") {
                    set_text(columns, &mut values, "status", "done".into());
                }
            }
            "brain_decisions" => {
                check_decision(columns, &values)?;
            }
            _ => {}
        }
        let owners = match table {
            "brain_decisions" | "plan_docs" => Some(("turn_id", &self.new_turns)),
            "plan_comments" => Some(("plan_doc_id", &self.new_plans)),
            "context_compactions" => Some(("conversation_id", &self.new_chats)),
            "message_branches" => Some(("message_id", &self.new_questions)),
            // One still waiting on screen has no question and stays out.
            "attachments" => Some(("message_id", &self.new_questions)),
            "attachment_chunks" => Some(("attachment_id", &self.new_attachments)),
            "eval_answers" => Some(("run_id", &self.new_evals)),
            // A chat that was here keeps its own queue.
            "prompt_queue" | "queue_state" => Some(("owner_id", &self.new_chats)),
            _ => None,
        };
        let is_foreign = owners.is_some_and(|(column, brought)| {
            !text_of(columns, &values, column).is_some_and(|id| brought.contains(id))
        });
        if is_foreign {
            self.report.skipped += 1;
            return Ok(());
        }
        let chat_column = match table {
            "conversations" => "id",
            _ => "conversation_id",
        };
        let chat = columns.iter().zip(&values).find_map(|(c, v)| match v {
            Some(Sql::Text(id)) if c.name == chat_column => Some(id.clone()),
            _ => None,
        });
        let id = text_of(columns, &values, "id").map(String::from);
        let inserted = insert(self.conn, table, columns, &values).map_err(|e| match (table, e) {
            // The table's own bounds.
            (
                "model_prices" | "eval_runs" | "eval_answers" | "prompt_queue" | "queue_state",
                StoreError::InvalidRecord,
            ) => StoreError::InvalidArchive,
            (_, e) => e,
        });
        match inserted? {
            true => {
                match table {
                    "messages" if text_of(columns, &values, "role") == Some("user") => {
                        self.new_questions.extend(id)
                    }
                    "conversations" => self.new_chats.extend(id),
                    "turns" => self.new_turns.extend(id),
                    "plan_docs" => self.new_plans.extend(id),
                    "attachments" => self.new_attachments.extend(id),
                    "eval_runs" => self.new_evals.extend(id),
                    _ => {}
                }
                self.report.imported += 1;
                self.touched.extend(chat);
            }
            false => self.report.skipped += 1,
        }
        Ok(())
    }

    fn connection_here(&self, columns: &[Column], values: &[Option<Sql>]) -> Option<String> {
        let id = text_of(columns, values, "connection_id")?;
        self.new_connections.get(id).cloned()
    }

    /// A chat that is already here takes the file's new turns but not its summaries.
    fn drop_missing_compaction(
        &self,
        columns: &[Column],
        values: &mut [Option<Sql>],
    ) -> Result<()> {
        let Some(at) = columns.iter().position(|c| c.name == "compaction_id") else {
            return Ok(());
        };
        let Some(Sql::Text(id)) = &values[at] else {
            return Ok(());
        };
        let is_here: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM context_compactions WHERE id = ?1)",
            [id],
            |r| r.get(0),
        )?;
        if !is_here {
            values[at] = None;
        }
        Ok(())
    }

    /// No folder path is taken from a file, and a clashing name gets a suffix.
    fn neutral_workspace(&self, index: usize, values: &mut [Option<Sql>]) -> Result<()> {
        let columns = &self.columns[index];
        let is_here = exists(self.conn, "workspaces", columns, values)?;
        for (column, value) in columns.iter().zip(values) {
            match (column.name.as_str(), value) {
                ("root_path", value) => *value = None,
                ("name", Some(Sql::Text(name))) if !is_here => {
                    *name = free_name(self.conn, "workspaces", name)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// The column takes its default.
fn drop_value(columns: &[Column], values: &mut [Option<Sql>], name: &str) {
    if let Some(at) = columns.iter().position(|c| c.name == name) {
        values[at] = None;
    }
}

fn set_text(columns: &[Column], values: &mut [Option<Sql>], name: &str, text: String) {
    if let Some(at) = columns.iter().position(|c| c.name == name) {
        values[at] = Some(Sql::Text(text));
    }
}

fn value_of<'a>(columns: &[Column], values: &'a [Option<Sql>], name: &str) -> Option<&'a Sql> {
    let found = columns.iter().zip(values).find(|(c, _)| c.name == name)?;
    found.1.as_ref().filter(|value| **value != Sql::Null)
}

fn text_of<'a>(columns: &[Column], values: &'a [Option<Sql>], name: &str) -> Option<&'a str> {
    match value_of(columns, values, name) {
        Some(Sql::Text(text)) => Some(text),
        _ => None,
    }
}

/// Security finding 71: a decision from a file holds only what this app writes itself. The closed
/// lists of `fallback` and `reason` are the table's own checks.
fn check_decision(columns: &[Column], values: &[Option<Sql>]) -> Result<()> {
    let text = |name: &str| text_of(columns, values, name);
    let not_written = [
        "route_chosen_json",
        "skills_chosen_json",
        "dropped_context_json",
        "risk_suggested",
    ];
    let is_named = |model: &str| match text("reason") {
        // The one it refused, so it may be any name.
        Some("not_local") => model.chars().count() <= MAX_MODEL_CHARS,
        _ => is_local_model(model),
    };
    let is_sound = not_written
        .iter()
        .all(|name| value_of(columns, values, name).is_none())
        && is_rewrite_sound(columns, values)
        && is_route_sound(columns, values)
        && is_context_sound(columns, values)
        && text("intent").is_none_or(|intent| INTENTS.contains(&intent))
        && text("model").is_none_or(is_named)
        && (matches!(
            value_of(columns, values, "is_on_device"),
            None | Some(Sql::Integer(0))
        ) || text("model").is_some() && text("reason") != Some("not_local"))
        && text("connection_id").is_none_or(|id| id.len() <= MAX_ID_BYTES)
        && text("prompt_versions_json").is_none_or(is_prompt_versions);
    is_sound.then_some(()).ok_or(StoreError::InvalidArchive)
}

/// A choice needs what was offered, and only an edit has words of its own.
fn is_rewrite_sound(columns: &[Column], values: &[Option<Sql>]) -> bool {
    let text = |name: &str| text_of(columns, values, name);
    let is_filled = |name: &str| text(name).is_some_and(|text| !text.trim().is_empty());
    match text("rewrite_result") {
        None | Some("none" | "accepted" | "rejected") if text("edited_text").is_some() => false,
        None | Some("none") => true,
        Some("accepted" | "rejected") => is_filled("rewritten_text"),
        Some("edited") => is_filled("rewritten_text") && is_filled("edited_text"),
        Some(_) => false,
    }
}

/// Turns were named by a call that took time and had no trouble.
fn is_context_sound(columns: &[Column], values: &[Option<Sql>]) -> bool {
    let is_there = |name: &str| value_of(columns, values, name).is_some();
    !is_there("context_count") || (is_there("context_ms") && !is_there("context_reason"))
}

/// An answer of its own was to a question, and was as sure as the user asked for.
fn is_route_sound(columns: &[Column], values: &[Option<Sql>]) -> bool {
    let is_there = |name: &str| value_of(columns, values, name).is_some();
    let share = |name: &str| match value_of(columns, values, name) {
        Some(Sql::Real(share)) => Some(*share),
        Some(Sql::Integer(whole)) => Some(*whole as f64),
        _ => None,
    };
    let is_sure = share("route_confidence")
        .zip(share("route_min"))
        .is_some_and(|(confidence, min)| confidence >= min);
    match value_of(columns, values, "answered_by_brain") {
        None | Some(Sql::Integer(0)) => !is_there("est_saved_micros"),
        _ => {
            is_sure
                && value_of(columns, values, "est_saved_micros").is_none_or(is_bounded)
                && is_there("route_ms")
                && !is_there("route_reason")
                && text_of(columns, values, "intent") == Some("question")
        }
    }
}

/// A small object of prompt names, or `null` for a function that did not run.
fn is_prompt_versions(json: &str) -> bool {
    let parsed = (json.len() <= MAX_VERSIONS_BYTES)
        .then(|| serde_json::from_str::<Map<String, Value>>(json).ok())
        .flatten();
    parsed.is_some_and(|versions| {
        versions.iter().all(|(name, version)| {
            let is_short = version.as_str().is_some_and(|v| v.len() <= MAX_ID_BYTES);
            name.len() <= MAX_ID_BYTES && (version.is_null() || is_short)
        })
    })
}

fn check_message(columns: &[Column], values: &[Option<Sql>]) -> Result<()> {
    let text = |name: &str| text_of(columns, values, name).unwrap_or("");
    check_imported(
        text("role"),
        text("origin"),
        text("content_json"),
        text("model_label"),
    )
}

/// As one written here: a kind that can be attached, with its bytes where that kind keeps them.
fn check_attachment(columns: &[Column], values: &[Option<Sql>]) -> Result<()> {
    let has_data = value_of(columns, values, "data_base64").is_some();
    let is_sound = match text_of(columns, values, "mime") {
        Some("text/plain") => !has_data,
        Some("image/png" | "image/jpeg" | "image/gif" | "image/webp") => has_data,
        _ => false,
    };
    is_sound.then_some(()).ok_or(StoreError::InvalidArchive)
}

/// No place on disk is taken from a file: opening one can call another machine.
fn keep_name_only(columns: &[Column], values: &mut [Option<Sql>]) {
    for (column, value) in columns.iter().zip(values) {
        if let ("path", Some(Sql::Text(path))) = (column.name.as_str(), value) {
            *path = path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        }
    }
}

/// Of the attachments after `last`: each is in the chat of its question and within the size one
/// can be attached with.
fn are_attachments_sound(conn: &Connection, last: i64) -> Result<bool> {
    let sql = "SELECT NOT EXISTS (SELECT 1 FROM attachments a \
         JOIN messages m ON m.id = a.message_id WHERE a.rowid > ?1 AND ( \
         a.conversation_id IS NOT m.conversation_id OR a.size_bytes > ?2 \
         OR length(a.data_base64) > ?3 OR (SELECT sum(length(CAST(c.text AS BLOB))) \
         FROM attachment_chunks c WHERE c.attachment_id = a.id) > ?4))";
    let limits = [MAX_BYTES, MAX_BASE64_BYTES, MAX_TEXT_BYTES].map(|n| n as i64);
    let [size, base64, text] = limits;
    Ok(conn.query_row(sql, [last, size, base64, text], |r| r.get(0))?)
}

/// The newest run is the one that is shown: one from a clock that was ahead would hide those made here.
fn end_evals_by_now(conn: &Connection, last: i64) -> Result<()> {
    conn.execute(
        "UPDATE eval_runs SET started_at = min(started_at, ?2), \
         finished_at = max(min(finished_at, ?2), min(started_at, ?2)) WHERE rowid > ?1",
        [last, now_ms()],
    )?;
    Ok(())
}

/// No more cases than the run has, each with both sides, and all of them where it is said to be finished.
fn are_evals_sound(conn: &Connection, last: i64) -> Result<bool> {
    let sql = "SELECT NOT EXISTS (SELECT 1 FROM (SELECT r.*, \
         (SELECT count(*) FROM eval_answers WHERE run_id = r.id AND side = 'base') AS base, \
         (SELECT count(*) FROM eval_answers WHERE run_id = r.id AND side = 'tested') AS tested \
         FROM eval_runs r WHERE r.rowid > ?1) WHERE base <> tested \
         OR tested > case_count OR (finished_at IS NOT NULL AND tested < case_count))";
    Ok(conn.query_row(sql, [last], |r| r.get(0))?)
}

/// As one written here: a line that can be kept, without a key, under an id of ours.
fn check_memory(columns: &[Column], values: &[Option<Sql>]) -> Result<()> {
    let text = text_of(columns, values, "content_text").unwrap_or("");
    let is_sound = text_of(columns, values, "id").is_some_and(|id| check_id(id).is_ok())
        && clean(text).is_ok_and(|line| line == text)
        && !is_key(text);
    is_sound.then_some(()).ok_or(StoreError::InvalidArchive)
}

/// New rows come after it. `table` is a name written here.
fn last_row(conn: &Connection, table: &str) -> Result<i64> {
    let sql = format!("SELECT coalesce(max(rowid), 0) FROM {table}");
    Ok(conn.query_row(&sql, [], |r| r.get(0))?)
}

impl Store {
    /// Security finding 68: the connections this file adds, on top of those noted before. Mini Brain
    /// does not take one of them by itself.
    fn brought_by(&self, incoming: &[ImportedConnection]) -> Result<Vec<String>> {
        let here = self.connections()?;
        let mut brought = self.imported_connections()?;
        for ImportedConnection { row, .. } in incoming {
            let is_here = here.iter().any(|h| {
                h.id == row.id && h.base_url == row.base_url && h.status_checked_at.is_some()
            });
            if !is_here && !brought.contains(&row.id) {
                brought.push(row.id.clone());
            }
        }
        Ok(brought)
    }

    /// The connections a file holds, for the caller to vet before `import_archive`.
    pub fn archive_connections(&self, path: &Path) -> Result<Vec<ImportedConnection>> {
        let columns = columns(&self.conn, "connections")?;
        let mut found = Vec::new();
        read_archive(path, |table, row| {
            if table != "connections" {
                return Ok(());
            }
            let is_finished = row.get("status_checked_at").is_some_and(Value::is_i64);
            values(&columns, row.clone())?;
            let created_at = row.get("created_at").and_then(Value::as_i64);
            let parsed = connection_row(&row).filter(|_| is_finished);
            let (Some(row), Some(created_at)) = (parsed, created_at) else {
                return Err(StoreError::InvalidArchive);
            };
            found.push(ImportedConnection {
                file_id: row.id.clone(),
                row,
                created_at,
            });
            (found.len() as u64 <= MAX_CONNECTIONS)
                .then_some(())
                .ok_or(StoreError::ArchiveTooLarge(Limit::Connections))
        })?;
        Ok(found)
    }

    /// All or nothing. `connections` are the vetted ones. No key is touched: the ids returned are
    /// records this import dropped, left marked unfinished so that their keys and then the records
    /// go now, by the caller, or at the next start.
    pub fn import_archive(
        &self,
        path: &Path,
        mode: ImportMode,
        connections: &[ImportedConnection],
    ) -> Result<(ImportReport, Vec<String>)> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        // Before a replace takes the local records away.
        let brought = self.brought_by(connections)?;
        let dropped = match mode {
            ImportMode::Replace => self.clear_for_replace(&tx, connections)?,
            ImportMode::Merge => Vec::new(),
        };
        let mut new_connections = HashMap::new();
        for ImportedConnection { file_id, row, .. } in connections {
            if self.connection(&row.id)?.is_none() {
                new_connections.insert(file_id.clone(), row.id.clone());
            }
        }
        let last_memory = last_row(&tx, "memory_items")?;
        let last_turn = last_row(&tx, "turns")?;
        let last_attachment = last_row(&tx, "attachments")?;
        let last_eval = last_row(&tx, "eval_runs")?;
        let last_queued = last_row(&tx, "prompt_queue")?;
        let mut importer = Importer {
            conn: &tx,
            columns: ARCHIVE_TABLES
                .iter()
                .map(|t| columns(&tx, t))
                .collect::<Result<_>>()?,
            seen: HashSet::new(),
            touched: HashSet::new(),
            new_questions: HashSet::new(),
            new_chats: HashSet::new(),
            new_turns: HashSet::new(),
            new_plans: HashSet::new(),
            new_attachments: HashSet::new(),
            new_evals: HashSet::new(),
            new_connections,
            store: self,
            chain: Chain::default(),
            report: ImportReport::default(),
        };
        read_archive(path, |table, row| importer.row(table, row))?;
        let Importer {
            chain,
            mut report,
            touched,
            ..
        } = importer;
        // Memory a file brings may be someone else's, and nobody takes notes from its turns.
        tx.execute(
            "UPDATE memory_items SET is_from_file = 1 WHERE rowid > ?1",
            [last_memory],
        )?;
        tx.execute(
            "UPDATE turns SET memory_read_at = started_at WHERE rowid > ?1 AND memory_read_at IS NULL",
            [last_turn],
        )?;
        // Whatever origin a file writes, what it brings is someone else's words (D151).
        for chat in touched {
            tx.execute(
                "UPDATE conversations SET has_outside_content = 1 WHERE id = ?1",
                [chat],
            )?;
        }
        if !brought.is_empty() {
            self.save_setting(IMPORTED, &json!(brought))?;
        }
        for connection in connections {
            if self.connection(&connection.row.id)?.is_some() {
                report.skipped += 1;
                continue;
            }
            self.add_imported_connection(&tx, connection)?;
            report.connections += 1;
            report.imported += 1;
        }
        // Nothing that was mid-answer when the file was written is still arriving here.
        end_interrupted(&tx, Interrupted::InAnArchive)?;
        // What a file brings waits until the user says to send it.
        tx.execute(
            "INSERT INTO queue_state (owner_kind, owner_id, paused, pause_reason, updated_at) \
             SELECT DISTINCT owner_kind, owner_id, 1, 'imported', created_at FROM prompt_queue \
             WHERE rowid > ?1 AND status = 'queued' GROUP BY owner_kind, owner_id \
             ON CONFLICT (owner_kind, owner_id) DO UPDATE SET paused = 1, pause_reason = 'imported'",
            [last_queued],
        )?;
        self.restore_audit(&tx, path, &chain, &mut report)?;
        let is_broken = tx
            .query_row("SELECT 1 FROM pragma_foreign_key_check", [], |_| Ok(()))
            .optional()?
            .is_some();
        end_evals_by_now(&tx, last_eval)?;
        let is_sound =
            are_attachments_sound(&tx, last_attachment)? && are_evals_sound(&tx, last_eval)?;
        if is_broken || !is_sound {
            return Err(StoreError::InvalidArchive);
        }
        let details = json!({ "rows": report.imported });
        self.insert_audit(&tx, &data_audit("data.import", details))?;
        tx.commit()?;
        Ok((report, dropped))
    }

    /// A connection that comes back under its own id is rewritten and keeps its key. The others
    /// give up their name and become unfinished adds.
    fn clear_for_replace(
        &self,
        tx: &Connection,
        incoming: &[ImportedConnection],
    ) -> Result<Vec<String>> {
        // The user's own memory belongs to no workspace.
        tx.execute_batch("DELETE FROM workspaces; DELETE FROM memory_items")?;
        let mut dropped = Vec::new();
        for local in self.connections()? {
            self.clear_brain_choice(&local.id)?;
            if incoming.iter().any(|c| c.row.id == local.id) {
                tx.execute("DELETE FROM connections WHERE id = ?1", [&local.id])?;
                continue;
            }
            tx.execute(
                "UPDATE connections SET status_checked_at = NULL, name = name || ' ' || id \
                 WHERE id = ?1",
                [&local.id],
            )?;
            dropped.push(local.id);
        }
        Ok(dropped)
    }

    fn add_imported_connection(
        &self,
        tx: &Connection,
        imported: &ImportedConnection,
    ) -> Result<()> {
        let row = &imported.row;
        self.clear_brain_choice(&row.id)?;
        tx.execute(
            "INSERT INTO connections (id, name, dialect, base_url, preset_id, data_route, status, \
             status_checked_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                row.id,
                free_name(tx, "connections", &row.name)?,
                row.dialect,
                row.base_url,
                row.preset_id,
                row.data_route,
                row.status,
                row.status_checked_at,
                imported.created_at,
            ],
        )?;
        Ok(())
    }
}

fn connection_row(row: &Map<String, Value>) -> Option<ConnectionRow> {
    let is_endless = row
        .values()
        .filter_map(Value::as_str)
        .any(|text| text.len() > MAX_CONNECTION_TEXT_BYTES);
    if is_endless {
        return None;
    }
    let text = |name: &str| row.get(name)?.as_str().map(String::from);
    Some(ConnectionRow {
        id: text("id")?,
        name: text("name")?,
        dialect: text("dialect")?,
        base_url: text("base_url")?,
        preset_id: text("preset_id"),
        data_route: text("data_route")?,
        status: text("status")?,
        status_checked_at: row.get("status_checked_at").and_then(Value::as_i64),
    })
}
