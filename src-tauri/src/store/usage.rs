//! One record per model request (FR-OBS-01, 07). Money is whole micro-dollars.
use super::raw_log::new_id;
use super::{now_ms, Result, Store, StoreError};
use crate::keychain::redact;
use rusqlite::types::Value as Sql;
use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};

const MAX_LABEL_CHARS: usize = 200;
/// The largest whole number every screen (JavaScript) shows exactly.
pub const MAX_FIGURE: i64 = 1 << 53;
const TOKENS_PER_PRICE: i128 = 1_000_000;

/// What a finished request reports. Prices are per million tokens, as they were when it was made.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewUsage {
    pub kind: String,
    pub conversation_id: Option<String>,
    pub turn_id: Option<String>,
    pub message_id: Option<String>,
    pub route_id: Option<String>,
    pub route_label: String,
    pub model_label: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub estimated: bool,
    pub price_in_micros: Option<i64>,
    pub price_out_micros: Option<i64>,
    pub ttft_ms: Option<i64>,
    pub total_ms: Option<i64>,
    pub status: String,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRow {
    pub id: String,
    pub conversation_id: Option<String>,
    pub turn_id: Option<String>,
    pub route_id: Option<String>,
    pub route_label: String,
    pub model_label: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub estimated: bool,
    pub cost_usd_micros: Option<i64>,
    pub ttft_ms: Option<i64>,
    pub total_ms: Option<i64>,
    pub status: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCost {
    pub model_label: String,
    pub requests: i64,
    /// Sum of the known costs; `unknown_cost` requests are not in it.
    pub cost_usd_micros: i64,
    pub unknown_cost: i64,
}

pub(super) const SELECT_USAGE: &str =
    "SELECT id, conversation_id, turn_id, route_id, route_label, model_label, tokens_in, \
     tokens_out, estimated, cost_usd_micros, ttft_ms, total_ms, status, created_at FROM usage_records";

pub(super) fn read_usage(r: &Row) -> rusqlite::Result<UsageRow> {
    Ok(UsageRow {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        turn_id: r.get(2)?,
        route_id: r.get(3)?,
        route_label: r.get(4)?,
        model_label: r.get(5)?,
        tokens_in: r.get(6)?,
        tokens_out: r.get(7)?,
        estimated: r.get(8)?,
        cost_usd_micros: r.get(9)?,
        ttft_ms: r.get(10)?,
        total_ms: r.get(11)?,
        status: r.get(12)?,
        created_at: r.get(13)?,
    })
}

/// The bounds of one column of a record, for a new one and for one from a file.
pub(super) fn is_bounded(value: &Sql) -> bool {
    match value {
        Sql::Integer(n) => (0..=MAX_FIGURE).contains(n),
        Sql::Text(text) => text.chars().count() <= MAX_LABEL_CHARS,
        _ => true,
    }
}

/// Tokens, and their prices per million.
pub struct Priced {
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub price_in_micros: Option<i64>,
    pub price_out_micros: Option<i64>,
}

/// Rounded half up to a whole micro-dollar; `None` when a price or a token count is unknown.
pub fn cost_of(u: &Priced) -> Result<Option<i64>> {
    let (Some(tokens_in), Some(tokens_out), Some(price_in), Some(price_out)) = (
        u.tokens_in,
        u.tokens_out,
        u.price_in_micros,
        u.price_out_micros,
    ) else {
        return Ok(None);
    };
    if [tokens_in, tokens_out, price_in, price_out]
        .iter()
        .any(|n| *n < 0)
    {
        return Err(StoreError::InvalidRecord);
    }
    let total = i128::from(tokens_in) * i128::from(price_in)
        + i128::from(tokens_out) * i128::from(price_out);
    let micros = (total + TOKENS_PER_PRICE / 2) / TOKENS_PER_PRICE;
    i64::try_from(micros)
        .map(Some)
        .map_err(|_| StoreError::InvalidRecord)
}

impl Store {
    /// Mini Brain has asked a model on this computer at least once.
    pub fn has_used_brain(&self) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM usage_records WHERE kind = 'brain')";
        Ok(self.conn.query_row(sql, [], |row| row.get(0))?)
    }

    pub fn add_usage(&self, u: &NewUsage) -> Result<()> {
        let cost = cost_of(&Priced {
            tokens_in: u.tokens_in,
            tokens_out: u.tokens_out,
            price_in_micros: u.price_in_micros,
            price_out_micros: u.price_out_micros,
        })?;
        let texts = [
            &u.conversation_id,
            &u.turn_id,
            &u.message_id,
            &u.route_id,
            &u.error_code,
        ];
        let figures = [u.tokens_in, u.tokens_out, u.ttft_ms, u.total_ms, cost];
        let is_sound = texts
            .into_iter()
            .flatten()
            .chain([&u.route_label, &u.model_label])
            .map(|t| Sql::Text(t.clone()))
            .chain(figures.into_iter().flatten().map(Sql::Integer))
            .all(|value| is_bounded(&value));
        if !is_sound {
            return Err(StoreError::InvalidRecord);
        }
        // A provider's message can quote the key it refused (NFR-SEC-02).
        self.conn.execute(
            "INSERT INTO usage_records (id, kind, conversation_id, turn_id, message_id, route_id, \
             route_label, model_label, tokens_in, tokens_out, estimated, cost_usd_micros, ttft_ms, \
             total_ms, status, error_code, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                new_id(),
                u.kind,
                u.conversation_id,
                u.turn_id,
                u.message_id,
                u.route_id,
                redact(&u.route_label),
                redact(&u.model_label),
                u.tokens_in,
                u.tokens_out,
                u.estimated,
                cost,
                u.ttft_ms,
                u.total_ms,
                u.status,
                u.error_code.as_deref().map(redact),
                now_ms()
            ],
        )?;
        Ok(())
    }

    /// Newest first, without the free calls of Mini Brain.
    pub fn usage_requests(&self, limit: u32) -> Result<Vec<UsageRow>> {
        let sql = format!(
            "{SELECT_USAGE} WHERE kind <> 'brain' ORDER BY created_at DESC, rowid DESC LIMIT ?1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([limit], read_usage)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn cost_by_model(&self, conversation_id: &str) -> Result<Vec<ModelCost>> {
        let mut stmt = self.conn.prepare(
            "SELECT model_label, count(*), total(cost_usd_micros), \
             count(*) - count(cost_usd_micros) FROM usage_records \
             WHERE conversation_id = ?1 AND kind <> 'brain' GROUP BY model_label ORDER BY min(rowid)",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            Ok(ModelCost {
                model_label: r.get(0)?,
                requests: r.get(1)?,
                // `total` cannot overflow the way `sum` does.
                cost_usd_micros: (r.get::<_, f64>(2)? as i64).min(MAX_FIGURE),
                unknown_cost: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
