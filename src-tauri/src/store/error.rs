use crate::keychain::KeychainError;
use rusqlite::ErrorCode;
use serde::{Serialize, Serializer};

/// Which limit of an archive was passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    File,
    Line,
    Rows,
    Connections,
}

/// Like `KeychainError`, only a code crosses out: SQLite and OS messages can quote row content (S2) or paths.
/// The cause is kept as the I/O kind or SQLite extended result code, never as message text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    Keychain(KeychainError),
    /// The database exists but its key is gone from the keychain (DATA-DICTIONARY OQ-D04).
    KeyMissing,
    KeyMismatch,
    AppendOnly,
    InvalidRecord,
    /// The item changed, or went, since it was read.
    MemoryConflict,
    /// Keys live in the OS keychain only.
    MemoryKey,
    MemoryFull,
    /// A chat has its 20 waiting messages.
    QueueFull,
    /// The item is being sent.
    QueueItemLocked,
    QueueTextTooLong,
    /// Nothing was sent: the queue is held, or it is not this item's turn.
    QueueHeld,
    /// The file to import is not a whole, well-formed archive.
    InvalidArchive,
    ArchiveVersion,
    ArchiveTooLarge(Limit),
    MigrationTampered,
    /// Written by a newer app version; opening it could corrupt what that version added.
    SchemaTooNew,
    Io(std::io::ErrorKind),
    Sqlite(i32),
    Failed,
}

impl StoreError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Keychain(_) => "db_keychain_failed",
            Self::KeyMissing => "db_key_missing",
            Self::KeyMismatch => "db_key_mismatch",
            Self::AppendOnly => "raw_log_append_only",
            Self::InvalidRecord => "invalid_record",
            Self::MemoryConflict => "memory_conflict",
            Self::MemoryKey => "memory_key",
            Self::MemoryFull => "memory_full",
            Self::QueueFull => "queue_full",
            Self::QueueItemLocked => "queue_item_locked",
            Self::QueueTextTooLong => "queue_text_too_long",
            Self::QueueHeld => "queue_held",
            Self::InvalidArchive => "invalid_archive",
            Self::ArchiveVersion => "archive_version",
            Self::ArchiveTooLarge(Limit::File) => "archive_too_large",
            Self::ArchiveTooLarge(Limit::Line) => "archive_line_too_long",
            Self::ArchiveTooLarge(Limit::Rows) => "archive_too_many_rows",
            Self::ArchiveTooLarge(Limit::Connections) => "archive_too_many_connections",
            Self::MigrationTampered => "migration_tampered",
            Self::SchemaTooNew => "db_schema_too_new",
            Self::Io(_) => "db_io_failed",
            Self::Sqlite(_) | Self::Failed => "db_failed",
        }
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for StoreError {}

impl Serialize for StoreError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl From<KeychainError> for StoreError {
    fn from(e: KeychainError) -> Self {
        Self::Keychain(e)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.kind())
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        let rusqlite::Error::SqliteFailure(err, msg) = &e else {
            return Self::Failed;
        };
        match err.code {
            ErrorCode::NotADatabase => Self::KeyMismatch,
            ErrorCode::ConstraintViolation
                if matches!(
                    msg.as_deref(),
                    Some("raw_log_append_only" | "audit_append_only" | "usage_append_only")
                ) =>
            {
                Self::AppendOnly
            }
            ErrorCode::ConstraintViolation => Self::InvalidRecord,
            _ => Self::Sqlite(err.extended_code),
        }
    }
}
