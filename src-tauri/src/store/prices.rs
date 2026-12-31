//! Prices the user set, by connection and model (FR-MDL-03).
use super::{now_ms, Result, Store};
use rusqlite::params;
use serde::{Deserialize, Serialize};

/// Micro US dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelPrice {
    pub in_micros: i64,
    pub out_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PricedModel {
    pub model: String,
    #[serde(flatten)]
    pub price: ModelPrice,
}

impl Store {
    pub fn model_prices(&self, connection_id: &str) -> Result<Vec<PricedModel>> {
        let mut stmt = self.conn.prepare(
            "SELECT upstream_model_id, price_in_micros, price_out_micros FROM model_prices \
             WHERE connection_id = ?1",
        )?;
        let rows = stmt.query_map([connection_id], |r| {
            Ok(PricedModel {
                model: r.get(0)?,
                price: ModelPrice {
                    in_micros: r.get(1)?,
                    out_micros: r.get(2)?,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `None` clears it. The table refuses a price out of range, and one of no connection.
    pub fn set_model_price(
        &self,
        connection_id: &str,
        model: &str,
        price: Option<&ModelPrice>,
    ) -> Result<()> {
        let Some(price) = price else {
            let sql =
                "DELETE FROM model_prices WHERE connection_id = ?1 AND upstream_model_id = ?2";
            self.conn.execute(sql, [connection_id, model])?;
            return Ok(());
        };
        self.conn.execute(
            "INSERT INTO model_prices (connection_id, upstream_model_id, price_in_micros, \
             price_out_micros, updated_at) VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (connection_id, upstream_model_id) DO UPDATE SET \
             price_in_micros = ?3, price_out_micros = ?4, updated_at = ?5",
            params![
                connection_id,
                model,
                price.in_micros,
                price.out_micros,
                now_ms()
            ],
        )?;
        Ok(())
    }
}
