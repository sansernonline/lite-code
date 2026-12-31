//! Attached files, copied into the database (FR-CTX-09). One that no question holds yet is waiting
//! on screen and goes at the next start.
use super::branches::BRANCHES;
use super::raw_log::new_id;
use super::{now_ms, Result, Store, StoreError};
use crate::attachments::{chunks, tokens_in};
use rusqlite::{params, OptionalExtension};
use serde_json::json;

pub struct NewAttachment<'a> {
    pub conversation_id: Option<&'a str>,
    pub path: &'a str,
    pub mime: &'a str,
    pub size_bytes: i64,
    pub token_estimate: i64,
    pub text: Option<&'a str>,
    pub data_base64: Option<&'a str>,
    pub is_local_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub conversation_id: Option<String>,
    pub path: String,
    pub mime: String,
    pub token_estimate: i64,
}

/// One that a request can carry the words of.
pub struct FileGoing {
    pub id: String,
    pub path: String,
    pub is_local_only: bool,
}

impl Store {
    pub fn add_attachment(&self, new: &NewAttachment) -> Result<String> {
        let id = new_id();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO attachments (id, conversation_id, kind, path, mime, size_bytes, \
             token_estimate, created_at, data_base64, is_local_only) \
             VALUES (?1, ?2, 'path', ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                new.conversation_id,
                new.path,
                new.mime,
                new.size_bytes,
                new.token_estimate,
                now_ms(),
                new.data_base64,
                new.is_local_only
            ],
        )?;
        let sql = "INSERT INTO attachment_chunks (id, attachment_id, seq, text, tokens) \
             VALUES (?1, ?2, ?3, ?4, ?5)";
        for (seq, piece) in new.text.map(chunks).unwrap_or_default().iter().enumerate() {
            let row = params![new_id(), id, seq as i64, piece, tokens_in(piece)];
            tx.execute(sql, row)?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn attachment(&self, id: &str) -> Result<Option<Attachment>> {
        let sql = "SELECT conversation_id, path, mime, token_estimate \
             FROM attachments WHERE id = ?1";
        let found = self.conn.query_row(sql, [id], |r| {
            Ok(Attachment {
                conversation_id: r.get(0)?,
                path: r.get(1)?,
                mime: r.get(2)?,
                token_estimate: r.get(3)?,
            })
        });
        Ok(found.optional()?)
    }

    pub fn attachment_data(&self, id: &str) -> Result<Option<String>> {
        let sql = "SELECT data_base64 FROM attachments WHERE id = ?1";
        Ok(self.conn.query_row(sql, [id], |r| r.get(0))?)
    }

    pub fn attachment_text(&self, id: &str) -> Result<String> {
        let mut stmt = self
            .conn
            .prepare("SELECT text FROM attachment_chunks WHERE attachment_id = ?1 ORDER BY seq")?;
        let pieces = stmt.query_map([id], |r| r.get::<_, String>(0))?;
        Ok(pieces.collect::<rusqlite::Result<_>>()?)
    }

    /// The files the shown branch of a chat holds, however long it is, and those of `waiting`.
    pub fn files_going(
        &self,
        conversation_id: Option<&str>,
        waiting: &[String],
    ) -> Result<Vec<FileGoing>> {
        // By what the questions name: one asked again names the file of the first. `+`: a chat
        // without files is not read through.
        let sql = format!(
            "{BRANCHES} SELECT id, path, is_local_only FROM attachments \
             WHERE id IN (SELECT value FROM json_each(?2)) OR (conversation_id = ?1 AND +id IN ( \
               SELECT b.value ->> 'attachmentId' FROM messages m, json_each(m.content_json) b \
               WHERE m.conversation_id = ?1 AND m.role = 'user' \
               AND m.id NOT IN (SELECT id FROM hidden)))"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![conversation_id, json!(waiting).to_string()], |r| {
            Ok(FileGoing {
                id: r.get(0)?,
                path: r.get(1)?,
                is_local_only: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// For good: the folder's grant may end, the copy stays.
    pub fn keep_attachment_local(&self, id: &str) -> Result<()> {
        let sql = "UPDATE attachments SET is_local_only = 1 WHERE id = ?1";
        self.conn.execute(sql, [id])?;
        Ok(())
    }

    /// How it was last sent.
    pub fn set_attachment_strategy(&self, id: &str, strategy: &str) -> Result<()> {
        let sql = "UPDATE attachments SET strategy = ?2 WHERE id = ?1";
        self.conn.execute(sql, [id, strategy])?;
        Ok(())
    }

    /// Only one no question holds: a sent one stays with its chat.
    pub fn remove_attachment(&self, id: &str) -> Result<()> {
        let sql = "DELETE FROM attachments WHERE id = ?1 AND message_id IS NULL";
        self.conn.execute(sql, [id])?;
        Ok(())
    }

    /// The question being written takes the files it names. One that is not there, or belongs to
    /// another chat, refuses the question. What a file says is not the user's words (FR-EXEC-12).
    pub(super) fn take_attachments(
        &self,
        conversation_id: &str,
        message_id: &str,
        ids: &[&str],
    ) -> Result<()> {
        for id in ids {
            let changed = self.conn.execute(
                "UPDATE attachments SET conversation_id = ?2, \
                 message_id = coalesce(message_id, ?3) \
                 WHERE id = ?1 AND coalesce(conversation_id, ?2) = ?2",
                params![id, conversation_id, message_id],
            )?;
            if changed == 0 {
                return Err(StoreError::InvalidRecord);
            }
        }
        if !ids.is_empty() {
            self.mark_outside_content(conversation_id)?;
        }
        Ok(())
    }
}
