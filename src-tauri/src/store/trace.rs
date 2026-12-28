//! The trace of a turn (FR-OBS-06): what the router, the context builder and the masker said, the
//! destinations called, and the usage records the requests left behind.
use super::raw_log::new_id;
use super::usage::{read_usage, SELECT_USAGE};
use super::{now_ms, Result, Store, StoreError, UsageRow};
use crate::keychain::redact;
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContextPart {
    pub category: String,
    pub tokens: i64,
    pub item_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskCount {
    pub kind: String,
    pub count: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TraceInput {
    pub routing_rule: String,
    /// Empty when nothing was sent.
    pub destinations: Vec<String>,
    pub context: Vec<ContextPart>,
    pub masking: Vec<MaskCount>,
    pub status: String,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnTrace {
    pub turn_id: String,
    pub status: String,
    pub error_code: Option<String>,
    pub routing_rule: Option<String>,
    pub destinations: Vec<String>,
    pub context: Vec<ContextPart>,
    pub masking: Vec<MaskCount>,
    pub requests: Vec<UsageRow>,
}

impl Store {
    /// Replaces what the turn's trace held; the turn has to exist.
    pub fn save_turn_trace(&self, turn_id: &str, trace: &TraceInput) -> Result<()> {
        let destinations =
            (!trace.destinations.is_empty()).then(|| redact(&trace.destinations.join("\n")));
        let tx = self.conn.unchecked_transaction()?;
        let changed = tx.execute(
            "UPDATE turns SET routing_rule = ?2, destination_summary = ?3, status = ?4, \
             error_code = ?5, ended_at = ?6 WHERE id = ?1",
            params![
                turn_id,
                redact(&trace.routing_rule),
                destinations,
                trace.status,
                trace.error_code,
                now_ms()
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::InvalidRecord);
        }
        tx.execute(
            "DELETE FROM context_ledger_entries WHERE turn_id = ?1",
            [turn_id],
        )?;
        tx.execute("DELETE FROM redaction_events WHERE turn_id = ?1", [turn_id])?;
        for part in &trace.context {
            tx.execute(
                "INSERT INTO context_ledger_entries (id, turn_id, category, tokens, item_count) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    new_id(),
                    turn_id,
                    part.category,
                    part.tokens,
                    part.item_count
                ],
            )?;
        }
        for mask in &trace.masking {
            tx.execute(
                "INSERT INTO redaction_events (id, turn_id, kind, count, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![new_id(), turn_id, mask.kind, mask.count, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The conversation's turns, newest first.
    pub fn turn_traces(&self, conversation_id: &str) -> Result<Vec<TurnTrace>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, status, error_code, routing_rule, destination_summary FROM turns \
             WHERE conversation_id = ?1 ORDER BY started_at DESC, rowid DESC LIMIT 50",
        )?;
        let turns = stmt.query_map([conversation_id], |r| {
            let destinations: Option<String> = r.get(4)?;
            Ok(TurnTrace {
                turn_id: r.get(0)?,
                status: r.get(1)?,
                error_code: r.get(2)?,
                routing_rule: r.get(3)?,
                destinations: destinations
                    .map(|d| d.lines().map(String::from).collect())
                    .unwrap_or_default(),
                context: Vec::new(),
                masking: Vec::new(),
                requests: Vec::new(),
            })
        })?;
        let mut traces = turns.collect::<rusqlite::Result<Vec<_>>>()?;
        for trace in &mut traces {
            self.fill_trace(trace)?;
        }
        Ok(traces)
    }

    fn fill_trace(&self, trace: &mut TurnTrace) -> Result<()> {
        let id = [&trace.turn_id];
        trace.context = self
            .conn
            .prepare_cached(
                "SELECT category, tokens, item_count FROM context_ledger_entries \
                 WHERE turn_id = ?1 ORDER BY rowid",
            )?
            .query_map(id, |r| {
                Ok(ContextPart {
                    category: r.get(0)?,
                    tokens: r.get(1)?,
                    item_count: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        trace.masking = self
            .conn
            .prepare_cached(
                "SELECT kind, count FROM redaction_events WHERE turn_id = ?1 ORDER BY rowid",
            )?
            .query_map(id, |r| {
                Ok(MaskCount {
                    kind: r.get(0)?,
                    count: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        // Mini Brain has its own step (`brain_decisions`).
        let sql = format!(
            "{SELECT_USAGE} WHERE turn_id = ?1 AND kind <> 'brain' ORDER BY created_at, rowid"
        );
        trace.requests = self
            .conn
            .prepare_cached(&sql)?
            .query_map(id, read_usage)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(())
    }
}
