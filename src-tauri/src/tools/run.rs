//! Commands and code: only through the gate, the sandbox and `proc::Runner`.
use super::engine::{denied, failed, request, Approved, Call, Host, Outcome};
use super::exec::Raw;
use super::input::{real, Language};
use super::messages;
use super::spec::Func;
use super::state::Toolbox;
use crate::policy::{Action, UserConfirmation};
use crate::proc::ExecError;
use crate::sandbox::messages::DENIED_AT_RUN;
use crate::sandbox::{
    CommandSpec, Gate, Job, Launcher, OrgPolicy, Profile, Refusal, Run, WriteRoots,
};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

impl Toolbox {
    pub(super) fn command(
        &self,
        host: Host,
        call: &Call,
        func: Func,
        line: String,
        (argv, cwd, seconds): (Vec<String>, Option<&Path>, u64),
        approved: Approved,
    ) -> Result<Raw, Outcome> {
        let cwd = self
            .run_folder(host, &call.conversation_id, cwd)
            .ok_or_else(|| denied(messages::NEEDS_GRANT))?;
        // The approval named this folder; a link put there since then names another.
        if real(&cwd.to_string_lossy()).as_ref() != Ok(&cwd) {
            return Err(denied(messages::FOLDER_MOVED));
        }
        let job = job(func, Action::Shell(line), approved);
        let rules = host.rules();
        let mut launcher = self.launcher(host, &rules, &call.conversation_id)?;
        let command = CommandSpec {
            argv,
            cwd,
            deadline: Duration::from_secs(seconds),
        };
        let run = host
            .runner
            .run_command(&mut launcher, job, &command, &call.run_id);
        let run = match run {
            Ok(run) => run,
            Err(ExecError::CutShort(cause)) => {
                return Ok(Raw {
                    unfinished: true,
                    ..Raw::tool(func, messages::cut_short(cause.as_ref()))
                })
            }
            Err(e) => return Err(refused(e)),
        };
        Ok(Raw {
            exit_code: run.exit_code,
            unfinished: run.exit_code.is_none(),
            notes: notes(&run, seconds),
            ..Raw::tool(func, format!("{}{}", run.stdout, run.stderr))
        })
    }

    pub(super) fn launcher<'a>(
        &'a self,
        host: Host<'a>,
        rules: &'a crate::policy::PolicyConfig,
        conversation: &str,
    ) -> Result<Launcher<'a>, Outcome> {
        let roots = self.writable(host, conversation);
        let write_roots = WriteRoots::new(&roots).map_err(|e| denied(messages::run_failed(&e)))?;
        let gate = Gate {
            store: host.store,
            policy: rules,
        };
        let profile = Profile {
            write_roots,
            ..Profile::default()
        };
        Ok(Launcher::new(
            self.backend.as_ref(),
            gate,
            profile,
            OrgPolicy::AlwaysOn,
        ))
    }

    pub(super) fn interpreter(&self, language: Language) -> Option<PathBuf> {
        find_interpreter(self.search_path.as_deref()?, language)
    }
}

/// A job the gate checks again. The confirmation exists only for a call the user (or their
/// allowance for this run) let through; it is minted here, never taken from outside. The run's
/// taint was judged before that question, so the answer covers it.
pub(super) fn job(func: Func, action: Action, approved: Approved) -> Job {
    let approval = approved
        .by_user
        .then(|| UserConfirmation::approved(&approved.pending_id));
    Job {
        pending_id: approved.pending_id,
        request: request(func, action, &[]),
        approval,
    }
}

/// A runtime already on the machine; nothing is downloaded. The Windows Store's stand-in for
/// `python` only opens the store, so it is passed over.
pub fn find_interpreter(path: &OsStr, language: Language) -> Option<PathBuf> {
    let names: &[&str] = match language {
        Language::Python => &["python3", "python"],
        Language::Javascript => &["node"],
    };
    let suffix = std::env::consts::EXE_SUFFIX;
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute() && !dir.to_string_lossy().contains("WindowsApps"))
        .flat_map(|dir| names.iter().map(move |n| dir.join(format!("{n}{suffix}"))))
        .find(|file| file.is_file())
}

pub(super) fn code_argv(program: PathBuf, language: Language, code: &str) -> Vec<String> {
    let flags: &[&str] = match language {
        Language::Python => &["-I", "-c"],
        Language::Javascript => &["-e"],
    };
    std::iter::once(program.display().to_string())
        .chain(flags.iter().map(|f| f.to_string()))
        .chain([code.to_string()])
        .collect()
}

/// The program as the gate reads and the audit log keeps it.
pub(super) fn code_line(language: Language, code: &str) -> String {
    let run = match language {
        Language::Python => "python -I -c",
        Language::Javascript => "node -e",
    };
    format!("{run} \"{}\"", code.replace('"', "\\\""))
}

/// What Lite Code says about the run; kept whole when the output is cut.
fn notes(run: &Run, seconds: u64) -> String {
    let mut text = String::new();
    if run.timed_out {
        text.push('\n');
        text.push_str(&crate::proc::messages::timed_out(seconds));
    } else if run.exit_code.is_none() {
        text.push('\n');
        text.push_str(messages::NO_EXIT_CODE);
    }
    for blocked in &run.blocked {
        let target = crate::fs::plain(blocked.target.as_ref());
        text.push_str(&format!("\nsandbox: {:?} {target}", blocked.kind));
    }
    text
}

pub(super) fn refused(error: ExecError) -> Outcome {
    if let Some(message) = error.message() {
        return denied(message);
    }
    match error {
        ExecError::Refused(Refusal::ReadOnly(text)) => denied(text),
        ExecError::Refused(Refusal::Io(e)) => failed(messages::run_failed(&e)),
        ExecError::Refused(Refusal::Audit(_)) => denied(messages::STORE_FAILED),
        ExecError::Refused(Refusal::Blocked(b)) => {
            denied(crate::policy::messages::protected_write(&b.target))
        }
        ExecError::Refused(_) => denied(DENIED_AT_RUN),
        _ => denied(messages::CANCELLED),
    }
}
