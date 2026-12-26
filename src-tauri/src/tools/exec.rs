//! Runs a call that may run: what is refused before asking, the dispatch, and the one way a
//! result leaves. Every result is labelled with where it came from, masked, and cut to a limit.
use super::engine::{agent, denied, failed, now_ms, Approved, Call, Host, Outcome, ToolResult};
use super::input::{real, Input};
use super::messages;
use super::run::{code_argv, code_line};
use super::spec::Func;
use super::state::Toolbox;
use crate::fs::{
    command_reads_secret, enable_tool, mask, mask_for_cloud, program_reads_secret, Access,
    Checkpoint, FileOpKind, FsError, GrantLevel, GrantStatus, Masked, ModelMode, Session,
    ToolReach,
};
use crate::policy::{has_percent_modifier, ExternalSource};
use crate::sandbox::messages::{RUN_READ_ONLY, WRITE_READ_ONLY};
use crate::sandbox::{names_network_path, shell_argv, SandboxStatus, Text};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX_RESULT_CHARS: usize = 30_000;
const MAX_NOTE_CHARS: usize = 2_000;

pub(super) struct Raw {
    pub source: ExternalSource,
    pub origin: &'static str,
    pub text: String,
    pub truncated: bool,
    pub exit_code: Option<i32>,
    pub http_status: Option<u16>,
    /// A command that ended without an exit code.
    pub unfinished: bool,
    /// Lines of Lite Code's own that the cut must not take.
    pub notes: String,
}

impl Raw {
    pub(super) fn file(path: &Path, text: String) -> Self {
        Self {
            source: ExternalSource::File(path.display().to_string()),
            origin: "file_content",
            text,
            truncated: false,
            exit_code: None,
            http_status: None,
            unfinished: false,
            notes: String::new(),
        }
    }

    pub(super) fn tool(func: Func, text: String) -> Self {
        Self {
            source: ExternalSource::ToolResult(func.key().into()),
            origin: "tool_result",
            ..Self::file(Path::new(""), text)
        }
    }
}

impl Toolbox {
    /// Refusals known before asking: no point in a question about something that cannot happen.
    pub(super) fn preflight(
        &self,
        host: Host,
        conversation: &str,
        input: &Input,
    ) -> Result<Option<Outcome>, String> {
        let is_confined = matches!(self.backend.status(), SandboxStatus::Available);
        if let Some(refusal) = self.private_refusal(host, conversation, input) {
            return Ok(Some(denied(refusal)));
        }
        Ok(match input {
            Input::Shell { .. } | Input::Code { .. } if !is_confined => Some(denied(RUN_READ_ONLY)),
            Input::Write { .. } if !is_confined => Some(denied(WRITE_READ_ONLY)),
            Input::Write { path, .. } => {
                let checked = self.in_session(host, conversation, None, |s| {
                    self.files.check(s, FileOpKind::Write, path)
                });
                match checked {
                    Ok(Access::Deny(reason)) => Some(denied(reason)),
                    Ok(_) => None,
                    Err(e) => Some(denied(fs_message(e))),
                }
            }
            Input::Shell { command, cwd, .. } => {
                if names_network(command, Text::Shell) {
                    return Ok(Some(denied(messages::NETWORK_PATH)));
                }
                // `cmd` stops at the first line break, so less would run than was approved.
                if cfg!(windows) && command.chars().any(|c| c.is_control() && c != '\t') {
                    return Ok(Some(denied(messages::CONTROL_IN_COMMAND)));
                }
                if cfg!(windows) && has_percent_modifier(command) {
                    return Ok(Some(denied(messages::PERCENT_MODIFIER)));
                }
                self.refused_command(
                    host,
                    conversation,
                    command,
                    cwd.as_deref(),
                    command_reads_secret,
                )
            }
            Input::Code {
                code,
                language,
                cwd,
            } => {
                if names_network(code, Text::Code) {
                    return Ok(Some(denied(messages::NETWORK_PATH)));
                }
                if self.interpreter(*language).is_none() {
                    return Ok(Some(denied(messages::NO_INTERPRETER)));
                }
                let line = code_line(*language, code);
                self.refused_command(
                    host,
                    conversation,
                    &line,
                    cwd.as_deref(),
                    program_reads_secret,
                )
            }
            _ => None,
        })
    }

    fn refused_command(
        &self,
        host: Host,
        conversation: &str,
        line: &str,
        cwd: Option<&Path>,
        reads_secret: fn(&str, &Path) -> Option<String>,
    ) -> Option<Outcome> {
        let Some(cwd) = self.run_folder(host, conversation, cwd) else {
            return Some(denied(messages::NEEDS_GRANT));
        };
        let found = reads_secret(line, &cwd);
        let checked = self.in_session(host, conversation, None, |s| {
            self.files.refuse_secret(s, line, found)
        });
        match checked {
            Ok(reason) => reason.map(denied),
            Err(e) => Some(denied(fs_message(e))),
        }
    }

    /// What a local-only workspace or folder forbids: anything that would take its content to a
    /// model or the network. Core does not know where the model is, so it counts as the cloud.
    fn private_refusal(&self, host: Host, conversation: &str, input: &Input) -> Option<String> {
        let mode = self.mode(host, conversation);
        match input {
            Input::Web { .. } => enable_tool(mode, ToolReach::Network).err(),
            Input::Shell { .. } | Input::Code { .. } if mode == ModelMode::LocalOnly => {
                Some(messages::LOCAL_ONLY_RUN.into())
            }
            // A command reads whatever the OS lets it, not only the folder it starts in.
            Input::Shell { .. } | Input::Code { .. } => {
                let grants = self.files.grants().list(now_ms());
                let is_kept = grants
                    .iter()
                    .any(|v| v.status == GrantStatus::Active && v.grant.local_only);
                is_kept.then(|| messages::LOCAL_ONLY_GRANT.into())
            }
            _ => None,
        }
    }

    pub(super) fn execute(
        &self,
        host: Host,
        call: &Call,
        input: &Input,
        approved: Approved,
    ) -> Outcome {
        // Asked again here: a grant or the mode may have changed while the request waited.
        if let Some(refusal) = self.private_refusal(host, &call.conversation_id, input) {
            return denied(refusal);
        }
        // On disk before anything happens: after a crash it must not read as "not run".
        let started = host
            .db()
            .mark_call_started(&call.conversation_id, &call.call_id);
        if started.is_err() {
            return denied(messages::STORE_FAILED);
        }
        let raw = match input {
            Input::Read { path } => self.read(host, call, path),
            Input::List { path } => self.list(host, call, path),
            Input::Search { path, query } => self.search(host, call, path, query),
            Input::Write { path, content } => self.write(host, call, path, content, approved),
            Input::Shell {
                command,
                cwd,
                seconds,
            } => {
                let argv = shell_argv(command);
                let line = command.clone();
                let spec = (argv, cwd.as_deref(), *seconds);
                self.command(host, call, Func::Shell, line, spec, approved)
            }
            Input::Code {
                code,
                language,
                cwd,
            } => match self.interpreter(*language) {
                Some(program) => {
                    let argv = code_argv(program, *language, code);
                    let line = code_line(*language, code);
                    let spec = (argv, cwd.as_deref(), 60);
                    self.command(host, call, Func::Code, line, spec, approved)
                }
                None => Err(denied(messages::NO_INTERPRETER)),
            },
            Input::Web { url } => self.fetch(host, url),
        };
        match raw {
            Ok(raw) => self.finish(host, call, raw),
            Err(outcome) => outcome,
        }
    }

    /// The one way out: masked (nothing goes if the masker fails), cut, labelled, and remembered
    /// as outside content of this chat.
    pub(super) fn finish(&self, host: Host, call: &Call, raw: Raw) -> Outcome {
        self.finish_with(host, call, raw, mask)
    }

    pub(super) fn finish_with(
        &self,
        host: Host,
        call: &Call,
        raw: Raw,
        masker: fn(&str) -> Masked,
    ) -> Outcome {
        // What changed something or sent an address out has done so by now, so a failure here
        // never reads as not done.
        let has_run = Func::parse(&call.name).is_some_and(|f| f.changes() || f == Func::Web);
        let (origin, exit_code) = (raw.origin, raw.exit_code);
        let lost = |refusal: &str, cause: &str| match has_run {
            true => unreported(origin, exit_code, cause),
            false => denied(refusal),
        };
        let is_outside = super::engine::is_outside(&raw.source);
        let chat = &call.conversation_id;
        // On the chat before the content leaves, whatever the screen does with it next.
        if is_outside && host.db().mark_outside_content(chat).is_err() {
            return lost(messages::STORE_FAILED, messages::NOT_RECORDED);
        }
        self.state().taint(&call.conversation_id, raw.source);
        let masked = |text: &str| mask_for_cloud(text, masker).map(|m| m.text);
        let (mut content, notes) = match (masked(&raw.text), masked(&raw.notes)) {
            (Ok(content), Ok(notes)) => (content, notes),
            (Err(message), _) | (_, Err(message)) => return lost(&message, &message),
        };
        let notes: String = notes.chars().take(MAX_NOTE_CHARS).collect();
        let room = MAX_RESULT_CHARS - notes.chars().count();
        let cut = content.char_indices().nth(room);
        if let Some((at, _)) = cut {
            content.truncate(at);
        }
        content.push_str(&notes);
        Outcome::Done {
            result: ToolResult {
                origin: raw.origin,
                content,
                truncated: raw.truncated || cut.is_some(),
                exit_code: raw.exit_code,
                http_status: raw.http_status,
                is_error: false,
                unfinished: raw.unfinished,
                page: None,
            },
        }
    }

    fn fetch(&self, host: Host, url: &str) -> Result<Raw, Outcome> {
        let stop = self.web_stop();
        if host.runner.is_halted() {
            return Err(denied(crate::proc::messages::STOPPED_REQUEST));
        }
        let entry = super::web::audit_entry(url);
        host.db()
            .append_audit(&entry)
            .map_err(|_| denied(messages::STORE_FAILED))?;
        let fetched = tauri::async_runtime::block_on(stop.run_until_cancelled(self.web.fetch(url)));
        let page = fetched
            .ok_or_else(|| denied(messages::CANCELLED))?
            .map_err(failed)?;
        Ok(Raw {
            source: ExternalSource::Web(url.into()),
            origin: "web_content",
            truncated: page.truncated,
            http_status: Some(page.status),
            ..Raw::file(Path::new(""), page.text)
        })
    }

    /// The paths the user granted this chat.
    fn granted(&self, host: Host, conversation: &str) -> Vec<(PathBuf, GrantLevel, bool)> {
        let workspace = host.db().conversation_workspace(conversation);
        let workspace = workspace.ok().flatten();
        let grants = self.files.grants().list(now_ms());
        grants
            .into_iter()
            .filter(|v| v.status == GrantStatus::Active)
            .map(|v| v.grant)
            .filter(|g| {
                let chat = g.conversation_id.as_deref();
                chat.is_none_or(|c| c == conversation)
            })
            .filter(|g| g.workspace_id.is_none() || g.workspace_id == workspace)
            .filter(|g| is_where_it_was(&g.path))
            .map(|g| (g.path, g.level, g.is_dir))
            .collect()
    }

    pub(super) fn writable(&self, host: Host, conversation: &str) -> Vec<PathBuf> {
        let granted = self.granted(host, conversation).into_iter();
        granted
            .filter(|(_, level, _)| *level != GrantLevel::ReadOnly)
            .map(|(path, ..)| path)
            .collect()
    }

    /// The granted folder a command starts in when the model names none.
    pub(super) fn default_folder(&self, host: Host, conversation: &str) -> Option<PathBuf> {
        let mut folders = self.granted(host, conversation).into_iter();
        let (path, ..) = folders.find(|(.., is_dir)| *is_dir)?;
        // Without the `\\?\` spelling, which `cmd` cannot start in.
        Some(real(&path.to_string_lossy()).unwrap_or(path))
    }

    /// Where a command runs: the folder asked for, if granted, else a granted folder.
    pub(super) fn run_folder(
        &self,
        host: Host,
        conversation: &str,
        cwd: Option<&Path>,
    ) -> Option<PathBuf> {
        let Some(cwd) = cwd else {
            return self.default_folder(host, conversation);
        };
        let checked = self.in_session(host, conversation, None, |s| {
            self.files.check(s, FileOpKind::List, cwd)
        });
        matches!(checked, Ok(Access::Allow)).then(|| cwd.to_path_buf())
    }

    /// `run` picks the checkpoint a write saves into (FR-FS-06); checks that save nothing pass
    /// `None`.
    pub(super) fn in_session<T>(
        &self,
        host: Host,
        conversation: &str,
        run: Option<&str>,
        work: impl FnOnce(&Session) -> T,
    ) -> T {
        let caller = agent();
        let checkpoint = match run {
            Some(run) => self
                .state()
                .run(conversation, run, &self.checkpoints)
                .checkpoint
                .clone(),
            None => Arc::new(Checkpoint::new(self.checkpoints.clone())),
        };
        let mode = self.mode(host, conversation);
        let store = host.db();
        work(&Session {
            store: &store,
            caller: &caller,
            conversation: Some(conversation),
            now: now_ms(),
            checkpoint: &checkpoint,
            mode,
        })
    }
}

/// A command also as `cmd` reads it, without the quotes and carets it drops. Elsewhere `//x` is an
/// ordinary path or a comment.
fn names_network(text: &str, kind: Text) -> bool {
    let as_cmd = || text.replace(['"', '^'], "");
    cfg!(windows)
        && (names_network_path(text, kind)
            || kind == Text::Shell && names_network_path(&as_cmd(), kind))
}

/// `FsError` as text; the OS cause is kept, file content never is.
pub(super) fn fs_message(error: FsError) -> String {
    match error {
        FsError::Denied(text) | FsError::WriteFailed(text) => text,
        FsError::Io(e) => messages::run_failed(&e),
        FsError::Audit(_) => messages::STORE_FAILED.into(),
        FsError::NeedsApproval => messages::REJECTED.into(),
    }
}

/// A granted folder that now leads elsewhere (swapped for a link) is not the one that was granted.
pub(super) fn is_where_it_was(granted: &Path) -> bool {
    // `real` refuses a network target before anything opens it, and drops the `\\?\` spelling.
    let resolved = real(&granted.to_string_lossy()).map(std::fs::canonicalize);
    matches!(resolved, Ok(Ok(now)) if now == granted)
}

/// It ran and what it answered cannot be handed on: the outcome is not known, never "not done".
fn unreported(origin: &'static str, exit_code: Option<i32>, cause: &str) -> Outcome {
    Outcome::Done {
        result: ToolResult {
            origin,
            content: messages::ran_unreported(cause),
            truncated: false,
            exit_code,
            http_status: None,
            is_error: true,
            unfinished: true,
            page: None,
        },
    }
}
