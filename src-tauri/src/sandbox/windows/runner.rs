//! The first process of a sandboxed run, started as the sandbox user (`launch`). It cuts its own
//! token down to a write-restricted one and runs the command with it: a token made from the
//! caller's own needs no privilege to hand to a child, one for another user would.
use super::{account, token};
use crate::proc::{run_tree_confined, Stop};
use crate::sandbox::{command_of, names_network_path, text_of, Text};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

/// The parent's deadline ends the run; this only has to outlast it.
const NO_DEADLINE: Duration = Duration::from_secs(30 * 24 * 3600);
/// Exit code when the runner itself fails, as a shell does for a command it cannot run.
const CANNOT_RUN: i32 = 126;

#[derive(Debug, Serialize, Deserialize)]
pub struct Spec {
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    /// The run's write roots; the runner derives their write SIDs itself (`account`).
    pub roots: Vec<PathBuf>,
}

/// Carries the spec: CreateProcessWithLogonW takes at most 1024 characters of command line, an
/// environment block up to 32767.
pub const SPEC_VAR: &str = "LITE_CODE_RUNNER_SPEC";

pub fn encode(spec: &Spec) -> io::Result<String> {
    Ok(serde_json::to_string(spec)?)
}

/// Only as the sandbox user, from its own unrestricted token: a sandboxed command that starts the
/// runner again gets nothing more than it has.
fn write_sids(roots: &[PathBuf]) -> io::Result<Vec<String>> {
    let account = account::load().ok_or_else(|| io::Error::other("no sandbox account"))?;
    if token::user_sid_text()? != account.sid || token::is_restricted()? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "not the sandbox runner",
        ));
    }
    let mut sids = vec![account::profile_write_sid()];
    for root in roots {
        sids.push(account::root_write_sid(root));
    }
    Ok(sids)
}

/// `\\host\share` (and `\\?\UNC\…`) is reached through Windows' SMB or WebDAV client, which
/// the user filters do not see (`wfp`); the program, its arguments and folder may not name one.
/// Local device paths (`\\?\C:\…`, `\\.\pipe\…`) stay allowed.
pub fn refuse_network_paths(spec: &Spec) -> io::Result<()> {
    let cwd = spec.cwd.to_string_lossy().into_owned();
    let argv = spec.argv.iter().enumerate();
    let mut words = argv
        .map(|(at, word)| (word, text_of(&spec.argv, at)))
        .chain([(&cwd, Text::Shell)]);
    match words.find(|(word, text)| names_network_path(word, *text)) {
        Some((word, _)) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("network path refused in the sandbox: {word}"),
        )),
        None => Ok(()),
    }
}

/// `lite-code sandbox run`: the exit code is the command's.
pub fn main() -> i32 {
    match run() {
        Ok(code) => code,
        Err(e) => {
            let _ = writeln!(io::stderr(), "lite-code sandbox runner: {e}");
            CANNOT_RUN
        }
    }
}

fn run() -> io::Result<i32> {
    let text = std::env::var(SPEC_VAR).map_err(|_| io::Error::other("no runner spec"))?;
    let spec: Spec = serde_json::from_str(&text)?;
    refuse_network_paths(&spec)?;
    let mut child = command_of(&spec.argv)?;
    let token = token::write_restricted(&write_sids(&spec.roots)?)?;
    child.current_dir(&spec.cwd).env_remove(SPEC_VAR);
    let run = run_tree_confined(child, NO_DEADLINE, &Stop::new(), &|process, _job| {
        token::assign(process, &token)
    })?;
    io::stdout().write_all(run.stdout.as_bytes())?;
    io::stderr().write_all(run.stderr.as_bytes())?;
    Ok(run.exit_code.unwrap_or(1))
}
