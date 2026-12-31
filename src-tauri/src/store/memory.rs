//! The three tiers of memory (FR-MEM-01 to 04, 07). What a tier may be seen from is decided here, and
//! the user's words always win over Mini Brain's.
use super::branches::BRANCHES;
use super::chat::{check_id, text_of};
use super::raw_log::new_id;
use super::{now_ms, Result, Store, StoreError};
use crate::memory::{is_key, is_sensitive};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

pub const MAX_ITEM_CHARS: usize = 1000;
/// Each tier of one chat, project or user; far above what a person keeps.
const MAX_TIER_ITEMS: i64 = 500;
/// Of Mini Brain's own items in one chat: the oldest makes room for the next, limits last of all.
const MAX_BRAIN_ITEMS: i64 = 40;
/// Turns read at once, so that a long silence does not turn into one long call.
const MAX_TURNS_READ: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Session,
    Project,
    User,
}

impl Tier {
    pub fn code(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Project => "project",
            Self::User => "user",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Goal,
    Constraint,
    PendingTask,
    RelatedPath,
    Decision,
    Other,
}

impl Category {
    pub fn code(self) -> &'static str {
        match self {
            Self::Goal => "goal",
            Self::Constraint => "constraint",
            Self::PendingTask => "pending_task",
            Self::RelatedPath => "related_path",
            Self::Decision => "decision",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryItem {
    pub id: String,
    pub tier: Tier,
    pub category: Category,
    pub text: String,
    pub author: String,
    pub last_used_at: Option<i64>,
    pub revision: i64,
    /// Someone else may have written it.
    pub is_from_file: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewMemory {
    pub tier: Tier,
    pub category: Category,
    pub text: String,
}

/// One thing Mini Brain read in the user's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub category: Category,
    pub text: String,
}

/// What Mini Brain may take notes from.
#[derive(Debug, Default)]
pub struct MemorySource {
    pub conversation_id: String,
    pub is_chat_enabled: Option<bool>,
    /// The user's own words, oldest first.
    pub texts: Vec<String>,
    pub turn_ids: Vec<String>,
}

/// A line that can be kept: trimmed, without line ends or characters that do not show.
pub fn clean(text: &str) -> Result<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let is_sound = !line.is_empty()
        && line.chars().count() <= MAX_ITEM_CHARS
        && !line.chars().any(char::is_control);
    is_sound.then_some(line).ok_or(StoreError::InvalidRecord)
}

/// As `tokensIn` of src/core/context/compaction/plan.ts.
fn tokens_in(text: &str) -> i64 {
    let ascii = text.chars().filter(char::is_ascii).count() as f64;
    let others = text.encode_utf16().count() as f64 - ascii;
    (ascii / 4.0 + others / 1.5).ceil() as i64
}

const COLUMNS: &str =
    "id, tier, category, content_text, author, last_used_at, revision, is_from_file";
/// Of the chat `?1`: its own, its project's and the user's.
const SEEN: &str = "(conversation_id = ?1 \
     OR workspace_id = (SELECT workspace_id FROM conversations WHERE id = ?1) OR tier = 'user')";

/// Of `SEEN`, what is switched on.
pub(super) const USED: &str = "(conversation_id = ?1 \
     OR workspace_id = (SELECT workspace_id FROM conversations WHERE id = ?1) OR tier = 'user') \
     AND enabled = 1 AND (tier <> 'project' OR EXISTS (SELECT 1 FROM workspaces w \
     WHERE w.id = memory_items.workspace_id AND w.project_memory_enabled = 1))";

fn read_item(r: &Row) -> rusqlite::Result<MemoryItem> {
    // The table's own checks allow no other word.
    let tier = match r.get::<_, String>(1)?.as_str() {
        "session" => Tier::Session,
        "project" => Tier::Project,
        _ => Tier::User,
    };
    let category = match r.get::<_, String>(2)?.as_str() {
        "goal" => Category::Goal,
        "constraint" => Category::Constraint,
        "pending_task" => Category::PendingTask,
        "related_path" => Category::RelatedPath,
        "decision" => Category::Decision,
        _ => Category::Other,
    };
    Ok(MemoryItem {
        id: r.get(0)?,
        tier,
        category,
        text: r.get(3)?,
        author: r.get(4)?,
        last_used_at: r.get(5)?,
        revision: r.get(6)?,
        is_from_file: r.get(7)?,
    })
}

impl Store {
    /// Everything this chat can see; without a chat, the default project's and the user's.
    pub fn memories(&self, conversation_id: Option<&str>) -> Result<Vec<MemoryItem>> {
        let (seen, scope) = match conversation_id {
            Some(id) => {
                check_id(id)?;
                (SEEN, id.to_owned())
            }
            None => (
                "(workspace_id = ?1 OR tier = 'user')",
                self.default_workspace()?,
            ),
        };
        let sql =
            format!("SELECT {COLUMNS} FROM memory_items WHERE {seen} ORDER BY created_at, rowid");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([scope], read_item)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn memory(&self, id: &str) -> Result<MemoryItem> {
        check_id(id)?;
        let sql = format!("SELECT {COLUMNS} FROM memory_items WHERE id = ?1");
        let found = self.conn.query_row(&sql, [id], read_item).optional()?;
        found.ok_or(StoreError::MemoryConflict)
    }

    /// The project of a chat, or the default one of a chat not created yet.
    fn project_of(&self, conversation_id: Option<&str>) -> Result<String> {
        let Some(id) = conversation_id else {
            return self.default_workspace();
        };
        check_id(id)?;
        let sql = "SELECT workspace_id FROM conversations WHERE id = ?1";
        let found = self.conn.query_row(sql, [id], |r| r.get(0)).optional()?;
        found.ok_or(StoreError::InvalidRecord)
    }

    /// The user's own item. The same words in the same tier are kept once.
    pub fn add_memory(&self, conversation_id: Option<&str>, new: &NewMemory) -> Result<MemoryItem> {
        let tx = self.conn.unchecked_transaction()?;
        let id = self.insert_memory(conversation_id, new, "user", false)?;
        tx.commit()?;
        self.memory(&id)
    }

    /// The id of the new item, or of the one with these words.
    fn insert_memory(
        &self,
        conversation_id: Option<&str>,
        new: &NewMemory,
        author: &str,
        is_from_file: bool,
    ) -> Result<String> {
        let text = clean(&new.text)?;
        if is_key(&text) {
            return Err(StoreError::MemoryKey);
        }
        let chat = match (new.tier, conversation_id) {
            (Tier::Session, None) => return Err(StoreError::InvalidRecord),
            (Tier::Session, id) => id,
            _ => None,
        };
        let project = match new.tier {
            Tier::Project => Some(self.project_of(conversation_id)?),
            _ => None,
        };
        let same = self
            .conn
            .query_row(
                "SELECT id FROM memory_items WHERE tier = ?1 AND conversation_id IS ?2 \
                 AND workspace_id IS ?3 AND content_text = ?4",
                params![new.tier.code(), chat, project, text],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = same {
            return Ok(id);
        }
        let count: i64 = self.conn.query_row(
            "SELECT count(*) FROM memory_items WHERE tier = ?1 AND conversation_id IS ?2 \
             AND workspace_id IS ?3",
            params![new.tier.code(), chat, project],
            |r| r.get(0),
        )?;
        if count >= MAX_TIER_ITEMS {
            return Err(StoreError::MemoryFull);
        }
        let id = new_id();
        self.conn.execute(
            "INSERT INTO memory_items (id, tier, workspace_id, conversation_id, category, content_text, \
             author, explicit_sensitive, token_estimate, is_from_file, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
            params![
                id,
                new.tier.code(),
                project,
                chat,
                new.category.code(),
                text,
                author,
                author == "user" && is_sensitive(&text),
                tokens_in(&text),
                is_from_file,
                now_ms()
            ],
        )?;
        Ok(id)
    }

    /// The user's words for an item as they last saw it; `MemoryConflict` when it has changed since.
    pub fn update_memory(
        &self,
        id: &str,
        revision: i64,
        category: Category,
        text: &str,
    ) -> Result<MemoryItem> {
        let text = clean(text)?;
        if is_key(&text) {
            return Err(StoreError::MemoryKey);
        }
        let changed = self.conn.execute(
            "UPDATE memory_items SET category = ?3, content_text = ?4, author = 'user', \
             explicit_sensitive = ?5, token_estimate = ?6, updated_at = ?7, revision = revision + 1 \
             WHERE id = ?1 AND revision = ?2",
            params![
                id,
                revision,
                category.code(),
                text,
                is_sensitive(&text),
                tokens_in(&text),
                now_ms()
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::MemoryConflict);
        }
        self.memory(id)
    }

    /// `None` for one that is gone.
    pub fn memory_revision(&self, id: &str) -> Result<Option<i64>> {
        let sql = "SELECT revision FROM memory_items WHERE id = ?1";
        Ok(self.conn.query_row(sql, [id], |r| r.get(0)).optional()?)
    }

    /// The item as `new` says, in another tier. What a file brought stays marked.
    pub fn move_memory(
        &self,
        conversation_id: Option<&str>,
        id: &str,
        revision: i64,
        new: &NewMemory,
    ) -> Result<MemoryItem> {
        let tx = self.conn.unchecked_transaction()?;
        let is_from_file: Option<bool> = tx
            .query_row(
                "DELETE FROM memory_items WHERE id = ?1 AND revision = ?2 RETURNING is_from_file",
                params![id, revision],
                |r| r.get(0),
            )
            .optional()?;
        let is_from_file = is_from_file.ok_or(StoreError::MemoryConflict)?;
        let id = self.insert_memory(conversation_id, new, "user", is_from_file)?;
        tx.commit()?;
        self.memory(&id)
    }

    /// Already gone is as good as deleted.
    pub fn delete_memory(&self, id: &str) -> Result<()> {
        check_id(id)?;
        self.conn
            .execute("DELETE FROM memory_items WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Of the project only: the chats' and the user's own stay.
    pub fn clear_project_memory(&self, conversation_id: Option<&str>) -> Result<usize> {
        let project = self.project_of(conversation_id)?;
        let sql = "DELETE FROM memory_items WHERE tier = 'project' AND workspace_id = ?1";
        Ok(self.conn.execute(sql, [project])?)
    }

    /// From a file the user chose: all of them or none. How many were new.
    pub fn import_project_memory(
        &self,
        conversation_id: Option<&str>,
        items: &[(Category, String)],
    ) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let count = |store: &Self| -> Result<i64> {
            let sql = "SELECT count(*) FROM memory_items";
            Ok(store.conn.query_row(sql, [], |r| r.get(0))?)
        };
        let before = count(self)?;
        for (category, text) in items {
            let new = NewMemory {
                tier: Tier::Project,
                category: *category,
                text: text.clone(),
            };
            self.insert_memory(conversation_id, &new, "user", true)?;
        }
        let added = count(self)? - before;
        tx.commit()?;
        Ok(added as usize)
    }

    /// Nobody takes notes from a turn whose question is not the user's own new words, or that was asked
    /// while the notes were off.
    pub fn skip_notes(&self, turn_id: &str) -> Result<()> {
        let sql = "UPDATE turns SET memory_read_at = started_at WHERE id = ?1";
        self.conn.execute(sql, [turn_id])?;
        Ok(())
    }

    /// The question of a turn that is running, in the user's own words.
    pub fn running_question(&self, turn_id: &str) -> Result<(String, String)> {
        check_id(turn_id)?;
        let sql = "SELECT t.conversation_id, m.content_json FROM turns t \
                   JOIN messages m ON m.id = t.user_message_id WHERE t.id = ?1 AND t.status = 'running'";
        let found: Option<(String, String)> = self
            .conn
            .query_row(sql, [turn_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let (chat, content) = found.ok_or(StoreError::InvalidRecord)?;
        Ok((chat, text_of(&content)?))
    }

    /// What goes to the model with a question of this chat, whichever model that is (FR-MEM-07).
    pub fn use_memories(&self, conversation_id: &str) -> Result<Vec<MemoryItem>> {
        check_id(conversation_id)?;
        let tx = self.conn.unchecked_transaction()?;
        let sql =
            format!("SELECT {COLUMNS} FROM memory_items WHERE {USED} ORDER BY created_at, rowid");
        let items: Vec<MemoryItem> = tx
            .prepare(&sql)?
            .query_map([conversation_id], read_item)?
            .collect::<rusqlite::Result<_>>()?;
        if !items.is_empty() {
            tx.execute(
                &format!(
                    "UPDATE conversations SET has_outside_content = 1 WHERE id = ?1 AND EXISTS ( \
                     SELECT 1 FROM memory_items WHERE {USED} AND is_from_file = 1)"
                ),
                [conversation_id],
            )?;
            tx.execute(
                &format!("UPDATE memory_items SET last_used_at = ?2 WHERE {USED}"),
                params![conversation_id, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(items)
    }

    /// The turns of this one's chat that nobody took notes from, up to this one.
    pub fn memory_source(&self, turn_id: &str) -> Result<MemorySource> {
        check_id(turn_id)?;
        let sql = "SELECT t.conversation_id, c.brain_enabled FROM turns t \
                   JOIN conversations c ON c.id = t.conversation_id WHERE t.id = ?1";
        let found = self
            .conn
            .query_row(sql, [turn_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let (conversation_id, is_chat_enabled): (String, Option<bool>) =
            found.ok_or(StoreError::InvalidRecord)?;
        // `skip_notes` leaves out the rounds that send the app's words; an approved plan once more here.
        let sql = format!(
            "{BRANCHES} SELECT t.id, m.content_json FROM turns t \
             JOIN messages m ON m.id = t.user_message_id \
             WHERE t.conversation_id = ?1 AND t.status <> 'running' AND t.memory_read_at IS NULL \
             AND t.direct_send = 0 AND m.id NOT IN (SELECT id FROM hidden) \
             AND NOT EXISTS (SELECT 1 FROM plan_docs p WHERE p.run_turn_id = t.id) \
             ORDER BY m.created_at DESC, m.rowid DESC LIMIT ?2"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![conversation_id, MAX_TURNS_READ as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut turns = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        turns.reverse();
        let mut source = MemorySource {
            conversation_id,
            is_chat_enabled,
            ..MemorySource::default()
        };
        for (id, content) in turns {
            source.turn_ids.push(id);
            source.texts.push(text_of(&content)?);
        }
        Ok(source)
    }

    /// Mini Brain's notes, and that their turns were read, in one commit. How many items changed.
    pub fn save_notes(&self, source: &MemorySource, notes: &[Note]) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut changed = 0;
        for note in notes {
            changed += usize::from(self.save_note(&source.conversation_id, note)?);
        }
        tx.execute(
            "DELETE FROM memory_items WHERE conversation_id = ?1 AND author = 'mini_brain' \
             AND id NOT IN (SELECT id FROM memory_items WHERE conversation_id = ?1 \
             AND author = 'mini_brain' ORDER BY category IN ('goal', 'constraint') DESC, \
             updated_at DESC, rowid DESC LIMIT ?2)",
            params![source.conversation_id, MAX_BRAIN_ITEMS],
        )?;
        for id in &source.turn_ids {
            tx.execute(
                "UPDATE turns SET memory_read_at = ?2 WHERE id = ?1",
                params![id, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    fn save_note(&self, chat: &str, note: &Note) -> Result<bool> {
        let text = clean(&note.text)?;
        // The last word on what may be written without being told (BR-MEM-020).
        if is_sensitive(&text) || is_key(&text) {
            return Ok(false);
        }
        let known: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM memory_items WHERE conversation_id = ?1 AND content_text = ?2)",
            [chat, &text],
            |r| r.get(0),
        )?;
        if known {
            return Ok(false);
        }
        if note.category == Category::Goal {
            // A chat has one goal at a time, and one the user wrote stays.
            let goal: Option<(String, String)> = self
                .conn
                .query_row(
                    "SELECT id, author FROM memory_items WHERE conversation_id = ?1 AND category = 'goal' \
                     ORDER BY author = 'user' DESC, created_at LIMIT 1",
                    [chat],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((id, author)) = goal {
                if author == "user" {
                    return Ok(false);
                }
                self.conn.execute(
                    "UPDATE memory_items SET content_text = ?2, token_estimate = ?3, updated_at = ?4, \
                     revision = revision + 1 WHERE id = ?1",
                    params![id, text, tokens_in(&text), now_ms()],
                )?;
                return Ok(true);
            }
        }
        let new = NewMemory {
            tier: Tier::Session,
            category: note.category,
            text,
        };
        match self.insert_memory(Some(chat), &new, "mini_brain", false) {
            Err(StoreError::MemoryFull) => Ok(false),
            other => other.map(|_| true),
        }
    }
}
