//! The file tool: reads through `fs::FileAccess`, writes through `proc::Runner`.
use super::engine::{denied, failed, now_ms, Approved, Call, Host, Outcome};
use super::exec::{fs_message, Raw};
use super::input::real;
use super::messages;
use super::run::{job, refused};
use super::spec::Func;
use super::state::Toolbox;
use crate::fs::{
    load_for, Access, DataRoute, FileOpKind, FsError, Query, SearchLimits, MAX_LOAD_BYTES,
};
use crate::policy::{Action, FileOp};
use std::path::Path;

impl Toolbox {
    pub(super) fn read(&self, host: Host, call: &Call, path: &Path) -> Result<Raw, Outcome> {
        if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_LOAD_BYTES) {
            return Err(failed(messages::TOO_LARGE));
        }
        // Treated as cloud-bound: the web view is not trusted to say where the text goes.
        self.in_session(host, &call.conversation_id, None, |s| {
            self.files.check_send(s, path, DataRoute::Cloud)
        })
        .map_err(|e| failed(fs_message(e)))?;
        let masked = load_for(path, DataRoute::Cloud).map_err(|e| failed(fs_message(e)))?;
        Ok(Raw::file(path, masked.text))
    }

    pub(super) fn list(&self, host: Host, call: &Call, path: &Path) -> Result<Raw, Outcome> {
        let entries = self
            .in_session(host, &call.conversation_id, None, |s| {
                self.files.cloud_allowed(s, path)?;
                self.files.list(s, path)
            })
            .map_err(|e| failed(fs_message(e)))?;
        let names: Vec<String> = entries
            .iter()
            .filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
            .collect();
        Ok(Raw::file(path, names.join("\n")))
    }

    pub(super) fn search(
        &self,
        host: Host,
        call: &Call,
        path: &Path,
        query: &str,
    ) -> Result<Raw, Outcome> {
        self.in_session(host, &call.conversation_id, None, |s| {
            self.files.check_search(s, path, query, DataRoute::Cloud)
        })
        .map_err(|e| failed(fs_message(e)))?;
        let wanted = Query {
            conversation: Some(&call.conversation_id),
            now: now_ms(),
            dir: path,
            needle: query,
            route: DataRoute::Cloud,
        };
        // No store lock from here: a long scan holds nothing up, and the stop ends it.
        let is_stopped = || {
            #[cfg(test)]
            if let Some(hook) = self.on_file {
                hook(host);
            }
            host.runner.is_halted()
        };
        let found = self
            .files
            .scan(&wanted, SearchLimits::default(), &is_stopped)
            .map_err(|e| match host.runner.is_halted() {
                true => denied(fs_message(e)),
                false => failed(fs_message(e)),
            })?;
        let lines: Vec<String> = found
            .hits
            .iter()
            .map(|h| format!("{}:{}: {}", h.path.display(), h.line_no, h.line))
            .collect();
        Ok(Raw {
            truncated: found.is_truncated,
            ..Raw::file(path, lines.join("\n"))
        })
    }

    pub(super) fn write(
        &self,
        host: Host,
        call: &Call,
        path: &Path,
        content: &str,
        approved: Approved,
    ) -> Result<Raw, Outcome> {
        // The approval named this file; a folder turned into a link since then names another.
        if real(&path.to_string_lossy()).as_deref() != Ok(path) {
            return Err(denied(messages::PATH_MOVED));
        }
        let run = Some(call.run_id.as_str());
        let checked = self.in_session(host, &call.conversation_id, run, |s| {
            let access = self.files.check(s, FileOpKind::Write, path)?;
            if let Access::Deny(reason) = access {
                return Err(FsError::Denied(reason));
            }
            s.checkpoint.save(path).map_err(FsError::Denied)
        });
        checked.map_err(|e| denied(fs_message(e)))?;
        let action = Action::File(FileOp::Write(path.display().to_string()));
        let job = job(Func::Write, action, approved);
        let rules = host.rules();
        let mut launcher = self.launcher(host, &rules, &call.conversation_id)?;
        host.runner
            .write_file(&mut launcher, job, content, &call.run_id)
            .map_err(refused)?;
        let done = format!("เขียน {} แล้ว ({} ไบต์)", path.display(), content.len());
        Ok(Raw::tool(Func::Write, done))
    }
}
