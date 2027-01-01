//! Export and import of all data (FR-DATA-02). One file, one JSON value per line: a header, a line
//! per row, and an end line with the row count, so a cut file is noticed. It is not encrypted, and
//! it holds no key: keys live in the keychain, which nothing here reads.
mod audit;
mod export;
mod import;
mod read;
mod rows;

pub use export::ExportReport;
pub use import::{ImportMode, ImportReport, ImportedConnection};

/// Tables an export leaves out on purpose: approvals given on this machine never travel to another.
#[cfg(test)]
pub const NOT_EXPORTED: &[&str] = &[
    "tool_policies",
    "grants",
    "started_calls",
    // This machine's own settings, such as which local model is Mini Brain.
    "app_settings",
];

/// Every table that holds data, parents before children. A test fails when the schema has one more.
pub const ARCHIVE_TABLES: &[&str] = &[
    "workspaces",
    "conversations",
    "thread_toggles",
    "messages",
    "message_branches",
    "attachments",
    "attachment_chunks",
    "context_compactions",
    "turns",
    "context_items",
    "prompt_queue",
    "queue_state",
    "memory_items",
    "drafts",
    "context_ledger_entries",
    "redaction_events",
    "brain_decisions",
    "plan_docs",
    "plan_comments",
    "connections",
    "model_prices",
    "usage_records",
    "eval_runs",
    "eval_answers",
    "audit_events",
];

const FORMAT: &str = "lite-code-archive";
const SCHEMA_VERSION: i64 = 1;
// Export refuses whatever passes one of these, so no file is made that cannot be read back.
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;
const MAX_ROWS: u64 = 1_000_000;
const MAX_CONNECTIONS: u64 = 100;

/// How a column's values are written in the file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Integer,
    Real,
}

struct Column {
    name: String,
    kind: Kind,
    is_required: bool,
    is_key: bool,
}

/// Read from the database, so a column added by a later migration is carried without a change here.
fn columns(conn: &rusqlite::Connection, table: &str) -> super::Result<Vec<Column>> {
    let mut stmt =
        conn.prepare("SELECT name, type, \"notnull\", pk FROM pragma_table_info(?1) ORDER BY cid")?;
    let rows = stmt.query_map([table], |r| {
        let kind: String = r.get(1)?;
        let is_key = r.get::<_, i64>(3)? > 0;
        Ok(Column {
            name: r.get(0)?,
            kind: match kind.as_str() {
                "INTEGER" => Kind::Integer,
                "REAL" => Kind::Real,
                _ => Kind::Text,
            },
            is_required: r.get::<_, bool>(2)? || is_key,
            is_key,
        })
    })?;
    let mut columns: Vec<Column> = rows.collect::<rusqlite::Result<_>>()?;
    // Core's own marks: a file can neither set nor clear them.
    columns.retain(|c| !matches!(c.name.as_str(), "has_outside_content" | "is_from_file"));
    Ok(columns)
}
