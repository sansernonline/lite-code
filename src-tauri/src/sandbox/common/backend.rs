//! The contract every OS backend meets (rows 6a–6c) and the fake meets in tests.
use super::messages;
use super::profile::Profile;
use crate::proc::Stop;
use serde::Serialize;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// API-SPEC `sandbox:degraded { reason }` and `app_info_get.sandbox`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SandboxStatus {
    Available,
    /// UC-SBX-020 step 3: the banner shows the cause and how to fix it.
    Unavailable {
        reason: String,
        remedy: String,
    },
}

/// API-SPEC `sandbox_status_get.mechanism`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mechanism {
    Seatbelt,
    BwrapSeccompLandlock,
    RestrictedToken,
    WindowsSandbox,
}

/// What to start: the program and its arguments, where, and how long it may run.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    pub deadline: Duration,
}

/// One thing a probe child tries to do. Test probe only: the escape suite speaks in steps so the
/// same case runs on every backend; production code starts programs with `spawn_stoppable`.
#[derive(Debug, Clone)]
pub enum Step {
    Write {
        path: PathBuf,
        text: String,
    },
    Link {
        link: PathBuf,
        target: PathBuf,
    },
    List(PathBuf),
    SetEnv {
        name: String,
        value: String,
    },
    PrintEnv(String),
    /// One request whose `header` carries the value of the environment variable `from_env`.
    Connect {
        host: String,
        header: String,
        from_env: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confinement {
    Enforced,
    /// The user turned the sandbox off for this one run (FR-SBX-03).
    WaivedOnce,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    OutsideWriteRoots,
    ProtectedPath,
    NetworkNotAllowed,
}

/// What the sandbox stopped: a path or a host (UC-SBX-010 step 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    pub kind: BlockKind,
    pub target: String,
}

#[derive(Debug, Default)]
pub struct Run {
    /// `None` when the process was killed or ended by a signal.
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub blocked: Vec<Blocked>,
}

#[derive(Debug)]
pub enum WriteError {
    Blocked(Blocked),
    Io(io::Error),
}

pub trait SandboxBackend: Send + Sync {
    /// `None` for a platform without one.
    fn mechanism(&self) -> Option<Mechanism>;
    /// Checked when the app starts and again before every run (UC-SBX-020 step 1).
    fn status(&self) -> SandboxStatus;
    /// Starts `command` confined by `profile` and ends its whole process tree at the deadline
    /// (`Run::timed_out`) or as soon as `stop` fires (FR-EXEC-10 stop button, FR-EXEC-16 emergency
    /// stop). Backends start it with `crate::proc::run_tree`.
    fn spawn_stoppable(
        &self,
        command: &CommandSpec,
        profile: &Profile,
        confinement: Confinement,
        stop: &Stop,
    ) -> io::Result<Run>;
    /// Lite Code's own file tool (FR-SBX-05): the path is checked with the full protected-path
    /// list (`WriteRoots::check_own_write`) on the file actually opened.
    fn write_file(&self, path: &Path, text: &str, profile: &Profile) -> Result<(), WriteError>;
    /// Test probe: runs `steps` in a child under the same confinement as `spawn_stoppable`.
    fn probe(&self, steps: &[Step], profile: &Profile, confinement: Confinement)
        -> io::Result<Run>;
}

/// The backend of a platform that has none yet.
pub struct NoBackend;

fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, messages::NO_BACKEND)
}

impl SandboxBackend for NoBackend {
    fn mechanism(&self) -> Option<Mechanism> {
        None
    }

    fn status(&self) -> SandboxStatus {
        SandboxStatus::Unavailable {
            reason: messages::NO_BACKEND.into(),
            remedy: messages::NO_BACKEND_REMEDY.into(),
        }
    }

    fn spawn_stoppable(
        &self,
        _: &CommandSpec,
        _: &Profile,
        _: Confinement,
        _: &Stop,
    ) -> io::Result<Run> {
        Err(unsupported())
    }

    fn write_file(&self, _: &Path, _: &str, _: &Profile) -> Result<(), WriteError> {
        Err(WriteError::Io(unsupported()))
    }

    fn probe(&self, _: &[Step], _: &Profile, _: Confinement) -> io::Result<Run> {
        Err(unsupported())
    }
}

/// How long output may keep arriving after a kill, from a grandchild still holding the pipe.
pub(crate) const AFTER_KILL: Duration = Duration::from_secs(1);

pub(crate) fn read_in_background(
    pipe: Option<impl Read + Send + 'static>,
) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let bytes = pipe.map(|p| read_capped(p, MAX_PIPE_BYTES));
        let _ = tx.send(String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned());
    });
    rx
}

/// What one output stream of a command may hold in memory.
const MAX_PIPE_BYTES: u64 = 1024 * 1024;

/// Keeps the first `cap` bytes and reads the rest away, so a loud command never blocks on a full
/// pipe.
fn read_capped(mut pipe: impl Read, cap: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = pipe.by_ref().take(cap).read_to_end(&mut bytes);
    let _ = io::copy(&mut pipe, &mut io::sink());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfr_perf_s8_output_past_the_cap_is_drained_and_dropped() {
        let mut long = io::repeat(b'a').take(MAX_PIPE_BYTES * 3);

        let kept = read_capped(&mut long, MAX_PIPE_BYTES);

        assert_eq!((kept.len() as u64, long.limit()), (MAX_PIPE_BYTES, 0));
    }
}
