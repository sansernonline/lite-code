use super::{now_ms, Result, Store};
use rusqlite::{params, OptionalExtension, Row};
use serde_json::json;

/// The setting that lists connections from a file which nobody confirmed on this machine.
pub const IMPORTED: &str = "connections.imported";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionRow {
    pub id: String,
    pub name: String,
    pub dialect: String,
    pub base_url: String,
    pub preset_id: Option<String>,
    pub data_route: String,
    pub status: String,
    /// `None` until the add finished.
    pub status_checked_at: Option<i64>,
}

const SELECT: &str = "SELECT id, name, dialect, base_url, preset_id, data_route, status, \
     status_checked_at FROM connections";

fn read(r: &Row) -> rusqlite::Result<ConnectionRow> {
    Ok(ConnectionRow {
        id: r.get(0)?,
        name: r.get(1)?,
        dialect: r.get(2)?,
        base_url: r.get(3)?,
        preset_id: r.get(4)?,
        data_route: r.get(5)?,
        status: r.get(6)?,
        status_checked_at: r.get(7)?,
    })
}

impl Store {
    /// A new record is always unfinished; `status` and `status_checked_at` of `row` are ignored.
    pub fn insert_connection(&self, row: &ConnectionRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO connections (id, name, dialect, base_url, preset_id, data_route, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![row.id, row.name, row.dialect, row.base_url, row.preset_id, row.data_route, now_ms()],
        )?;
        Ok(())
    }

    pub fn connection(&self, id: &str) -> Result<Option<ConnectionRow>> {
        let sql = format!("{SELECT} WHERE id = ?1");
        Ok(self.conn.query_row(&sql, [id], read).optional()?)
    }

    pub fn connections(&self) -> Result<Vec<ConnectionRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!("{SELECT} ORDER BY created_at, rowid"))?;
        let rows = stmt.query_map([], read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The ids in `IMPORTED`.
    pub fn imported_connections(&self) -> Result<Vec<String>> {
        let ids = self.setting(IMPORTED)?;
        Ok(ids
            .and_then(|ids| serde_json::from_value(ids).ok())
            .unwrap_or_default())
    }

    /// Marks the add as finished, and an imported one as the user's own; `false` when there is no
    /// such record.
    pub fn confirm_connection(&self, id: &str, status: &str) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let changed = tx.execute(
            "UPDATE connections SET status = ?2, status_checked_at = ?3 WHERE id = ?1",
            params![id, status, now_ms()],
        )?;
        let mut imported = self.imported_connections()?;
        if imported.iter().any(|known| known == id) {
            imported.retain(|known| known != id);
            self.save_setting(IMPORTED, &json!(imported))?;
        }
        tx.commit()?;
        Ok(changed == 1)
    }

    pub fn delete_connection(&self, id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM connections WHERE id = ?1", [id])?;
        self.clear_brain_choice(id)?;
        tx.commit()?;
        Ok(())
    }
}
