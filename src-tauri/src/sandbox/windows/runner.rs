//! The first process of a sandboxed run, started as the sandbox user (`launch`). It cuts its own
//! token down to a write-restricted one and runs the command with it: a token made from the
//! caller's own needs no privilege to hand to a child, one for another user would.
use super::{account, token};
use crate::proc::{run_tree_confined, Stop};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::Command;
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
    let mut words = spec.argv.iter().chain([&cwd]);
    match words.find(|w| names_network_path(w)) {
        Some(word) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("network path refused in the sandbox: {word}"),
        )),
        None => Ok(()),
    }
}

/// `\\host…` or `//host…` anywhere in `word` where a path can start: not `https://host`, a local
/// device, a doubled separator inside a path (`C:\\work\\x`, as JSON and source code write it), or
/// `//` before a space (a comment, a division). Also NT's own `\??\UNC\host…`.
fn names_network_path(word: &str) -> bool {
    let word = word.replace('/', "\\");
    let mut from = 0;
    while let Some(at) = word[from..].find("\\\\").map(|i| from + i) {
        let rest = word[at..].trim_start_matches('\\');
        if !continues_a_path(&word[..at]) && names_remote(rest) {
            return true;
        }
        from = word.len() - rest.len();
    }
    word.match_indices("\\??\\").any(|(at, _)| {
        let before = &word[..at];
        let in_a_path = continues_a_path(before) || before.ends_with(['*', '?']);
        !in_a_path && !is_local(&word[at + 4..])
    })
}

/// Commands cmd accepts with the path right behind them (`dir\\host\share`).
const CMD_BUILTINS: [&str; 18] = [
    "call", "cd", "chdir", "copy", "del", "dir", "echo", "erase", "md", "mkdir", "mklink", "move",
    "pushd", "rd", "ren", "rmdir", "start", "type",
];

/// `before` ends in a URL scheme (not `file:`), a drive, or a name in a path. An option's value
/// may start right after it (`/G:\\host\share`, `-I\\host\share`), so that counts as a start.
fn continues_a_path(before: &str) -> bool {
    let ends_token = |c: char| c.is_whitespace() || "\"'`=,;([]{}<>|&^%@".contains(c);
    if before.ends_with('}') {
        let variable = before.rsplit(char::is_whitespace).next();
        return variable.is_some_and(|v| v.contains("${"));
    }
    let token = before.rsplit(ends_token).next().unwrap_or_default();
    if token.starts_with(['-', '\\']) || is_builtin_with_switches(token) {
        return false;
    }
    match token.strip_suffix(':') {
        // `FileSystem::\\host\share` is PowerShell's provider path.
        Some(scheme) => {
            !scheme.is_empty() && !scheme.ends_with(':') && !scheme.eq_ignore_ascii_case("file")
        }
        None => token.ends_with(|c: char| c.is_alphanumeric() || "_.-$~)".contains(c)),
    }
}

/// `dir` or `dir/b/s`, with `/` read as `\`.
fn is_builtin_with_switches(token: &str) -> bool {
    let mut parts = token.split('\\');
    let name = parts.next().unwrap_or_default();
    CMD_BUILTINS.iter().any(|b| name.eq_ignore_ascii_case(b)) && parts.all(|p| p.len() == 1)
}

/// What follows `\\` is a host (a name, or a variable that may hold one) or a device path that is
/// not local.
fn names_remote(rest: &str) -> bool {
    // cmd drops the quotes of `\\"host"\share`.
    let rest = rest.trim_start_matches(['"', '\'']);
    let device = [".\\", "?\\", "??\\"]
        .iter()
        .find_map(|m| rest.strip_prefix(m));
    match device {
        Some(path) => !is_local(path),
        None => rest.starts_with(|c: char| c.is_alphanumeric() || "_%$!^".contains(c)),
    }
}

/// A drive, volume, pipe or `NUL` after `\\?\` or `\\.\`. Everything else is refused, not only
/// `UNC`: `GLOBALROOT\Device\Mup` and `Global\UNC` lead to the network too, and `..` can.
fn is_local(path: &str) -> bool {
    let path = path.trim_start_matches('\\').to_ascii_lowercase();
    let drive = path.starts_with(|c: char| c.is_ascii_alphabetic()) && path[1..].starts_with(':');
    let known = ["volume{", "pipe\\", "nul"]
        .iter()
        .any(|k| path.starts_with(k));
    (drive || known) && !path.contains("\\..")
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
    let (program, args) = spec.argv.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    let token = token::write_restricted(&write_sids(&spec.roots)?)?;
    let mut child = Command::new(program);
    child.args(args).current_dir(&spec.cwd).env_remove(SPEC_VAR);
    let run = run_tree_confined(child, NO_DEADLINE, &Stop::new(), &|process, _job| {
        token::assign(process, &token)
    })?;
    io::stdout().write_all(run.stdout.as_bytes())?;
    io::stderr().write_all(run.stderr.as_bytes())?;
    Ok(run.exit_code.unwrap_or(1))
}
