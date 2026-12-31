//! Attaching a file and reading it back for a request (FR-CTX-09). The disk is read only here,
//! through the one door of `FileAccess`; a refused file is never opened.
use super::engine::{now_ms, Host};
use super::exec::fs_message;
use super::state::Toolbox;
use crate::attachments::{content_of, excerpt, tokens_in, Content, IMAGE_TOKENS, MAX_BYTES};
use crate::fs::{
    is_secret, mask, mask_for_cloud, Access, Checkpoint, FileOpKind, ModelMode, Session,
};
use crate::policy::{ActorType, Caller, ExternalSource, Tool};
use crate::store::{NewAttachment, Store};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MISSING: &str = "attachment_missing";
const SECRET: &str = "attachment_secret";

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Attached {
    Added {
        attachment_id: String,
        name: String,
        mime: String,
        tokens: i64,
    },
    /// Nothing of the file was kept. The web view words the code.
    Refused { name: String, code: &'static str },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Wanted {
    pub attachment_id: String,
    pub conversation_id: Option<String>,
    pub question: String,
    /// The room a text has; `None`: all of it.
    pub max_tokens: Option<i64>,
}

/// What goes into the request.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub text: Option<String>,
    pub data: Option<String>,
    pub is_partial: bool,
    pub tokens: i64,
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

impl Toolbox {
    pub(super) fn attach(
        &self,
        host: Host,
        conversation: Option<&str>,
        path: &Path,
        takes_images: bool,
    ) -> Result<Attached, String> {
        let name = name_of(path);
        let refused = |code| {
            Ok(Attached::Refused {
                name: name.clone(),
                code,
            })
        };
        // Checked with the lock held, read with it free again.
        let (real, is_local_only) = match self.readable(&host.db(), conversation, path)? {
            Ok(found) => found,
            Err(code) => return refused(code),
        };
        let mut bytes = Vec::new();
        let read =
            std::fs::File::open(&real).and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes));
        if read.is_err() {
            return refused(MISSING);
        }
        if bytes.len() as u64 > MAX_BYTES {
            return refused("attachment_too_big");
        }
        let (mime, text, data, tokens) = match content_of(&bytes) {
            Some(Content::Image(_)) if !takes_images => return refused("attachment_no_vision"),
            Some(Content::Image(mime)) => (mime, None, Some(STANDARD.encode(&bytes)), IMAGE_TOKENS),
            Some(Content::Text(text)) => {
                let tokens = tokens_in(&text);
                ("text/plain", Some(text), None, tokens)
            }
            None => return refused("attachment_unsupported"),
        };
        // As the grants keep theirs, so the two can be compared later.
        let stored_path = real.to_string_lossy();
        let new = NewAttachment {
            conversation_id: conversation,
            path: &stored_path,
            mime,
            size_bytes: bytes.len() as i64,
            token_estimate: tokens,
            text: text.as_deref(),
            data_base64: data.as_deref(),
            is_local_only,
        };
        let attachment_id = host.db().add_attachment(&new).map_err(|e| e.to_string())?;
        Ok(Attached::Added {
            attachment_id,
            name,
            mime: mime.into(),
            tokens,
        })
    }

    /// The real path and whether its folder is local-only, when the file may be read; else why not.
    /// It is resolved once: what is checked is what is opened.
    fn readable(
        &self,
        store: &Store,
        conversation: Option<&str>,
        path: &Path,
    ) -> Result<Result<(PathBuf, bool), &'static str>, String> {
        let is_named_secret = is_secret(path);
        let real = match std::fs::canonicalize(path) {
            Ok(real) => real,
            Err(_) if is_named_secret => return Ok(Err(SECRET)),
            Err(_) => return Ok(Err(MISSING)),
        };
        let checked = if is_named_secret { path } else { &real };
        let caller = Caller::new(ActorType::System, "attachment", &[Tool::FileRead])
            .expect("the system is not the user");
        let checkpoint = Checkpoint::new(self.checkpoints.clone());
        let session = Session {
            store,
            caller: &caller,
            conversation,
            now: now_ms(),
            checkpoint: &checkpoint,
            mode: ModelMode::Any,
        };
        let access = self
            .files
            .check(&session, FileOpKind::Read, checked)
            .map_err(fs_message)?;
        Ok(match access {
            Access::Allow => {
                let is_local_only = self.files.keeps_local(&real, conversation, session.now);
                Ok((real, is_local_only))
            }
            _ if is_secret(checked) => Err(SECRET),
            _ => Err("attachment_outside"),
        })
    }

    /// The name of a file that keeps the chat, with those of `waiting`, away from cloud models: its
    /// folder is, or was, local-only.
    pub(super) fn local_only_file(
        &self,
        store: &Store,
        chat: Option<&str>,
        waiting: &[String],
    ) -> crate::store::Result<Option<String>> {
        let mut found = None;
        for file in store.files_going(chat, waiting)? {
            let path = Path::new(&file.path);
            if !file.is_local_only {
                if !self.files.keeps_local(path, chat, now_ms()) {
                    continue;
                }
                store.keep_attachment_local(&file.id)?;
            }
            found = Some(name_of(path));
        }
        Ok(found)
    }

    /// For the request on its way out, which the web view cannot leave out. What cannot be looked at
    /// counts as local-only.
    pub fn has_local_only_file(
        &self,
        store: &Mutex<Store>,
        turn_id: Option<&str>,
        conversation_id: Option<&str>,
    ) -> bool {
        let store = store.lock().unwrap_or_else(|e| e.into_inner());
        let chat = match turn_id {
            Some(turn) => store.running_turn_chat(turn).ok().flatten(),
            None => conversation_id.map(String::from),
        };
        match chat {
            Some(chat) => !matches!(self.local_only_file(&store, Some(&chat), &[]), Ok(None)),
            None => turn_id.is_some(),
        }
    }

    /// The content of one attachment for one request, masked like a file read. Whether the chat may
    /// go to the model is `local_only_file`'s to say.
    pub(super) fn attachment_content(&self, host: Host, wanted: &Wanted) -> Result<Sent, String> {
        let (id, chat) = (&wanted.attachment_id, wanted.conversation_id.as_deref());
        let found = host.db().attachment(id).map_err(|e| e.to_string())?;
        let file = found
            .filter(|f| f.conversation_id.is_none() || f.conversation_id.as_deref() == chat)
            .ok_or(MISSING)?;
        // The chat's stored mark is read once per run of the app, which may have been before this.
        if let Some(chat) = chat {
            self.state().taint(chat, ExternalSource::File(file.path));
        }
        if file.mime.starts_with("image/") {
            let data = host.db().attachment_data(id).map_err(|e| e.to_string())?;
            return Ok(Sent {
                text: None,
                data,
                is_partial: false,
                tokens: file.token_estimate,
            });
        }
        self.text_of(host, wanted)
    }

    /// The database is free while a long text is masked and searched.
    fn text_of(&self, host: Host, wanted: &Wanted) -> Result<Sent, String> {
        let id = &wanted.attachment_id;
        let stored = host.db().attachment_text(id).map_err(|e| e.to_string())?;
        let masked = mask_for_cloud(&stored, mask)?.text;
        let is_partial = wanted
            .max_tokens
            .is_some_and(|max| tokens_in(&masked) > max);
        let text = match wanted.max_tokens {
            Some(max) if is_partial => excerpt(&masked, &wanted.question, max),
            _ => masked,
        };
        let strategy = if is_partial { "retrieval" } else { "full" };
        host.db()
            .set_attachment_strategy(id, strategy)
            .map_err(|e| e.to_string())?;
        Ok(Sent {
            tokens: tokens_in(&text),
            text: Some(text),
            data: None,
            is_partial,
        })
    }
}
