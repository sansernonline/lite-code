//! The contract every OS backend meets (rows 6a–6c) and the fake meets in tests.
use super::messages;
use super::profile::Profile;
use serde::Serialize;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{self, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
/// same case runs on every backend; production code starts programs with `spawn_command`.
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
    /// Starts `command` confined by `profile`, kills it at the deadline (`Run::timed_out`).
    fn spawn_command(
        &self,
        command: &CommandSpec,
        profile: &Profile,
        confinement: Confinement,
    ) -> io::Result<Run>;
    /// Lite Code's own file tool (FR-SBX-05): the path is checked with the full protected-path
    /// list (`WriteRoots::check_own_write`) on the file actually opened.
    fn write_file(&self, path: &Path, text: &str, profile: &Profile) -> Result<(), WriteError>;
    /// Test probe: runs `steps` in a child under the same confinement as `spawn_command`.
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

    fn spawn_command(&self, _: &CommandSpec, _: &Profile, _: Confinement) -> io::Result<Run> {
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
const AFTER_KILL: Duration = Duration::from_secs(1);

/// The timeout path every backend shares once it has wrapped the command in its sandbox: read the
/// output, kill the process at the deadline. Killing the whole tree (job object, process group)
/// is the backend's part of `process`.
pub fn run_until_deadline(mut command: process::Command, deadline: Duration) -> io::Result<Run> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let end = Instant::now() + deadline;
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let mut out = stdout.recv_timeout(end.saturating_duration_since(Instant::now()));
    let timed_out = out.is_err() || child_still_running(&mut child, end)?;
    if timed_out {
        child.kill()?;
        out = out.or_else(|_| stdout.recv_timeout(AFTER_KILL));
    }
    let status = child.wait()?;
    Ok(Run {
        exit_code: if timed_out { None } else { status.code() },
        stdout: out.unwrap_or_default(),
        stderr: stderr.recv_timeout(AFTER_KILL).unwrap_or_default(),
        timed_out,
        blocked: Vec::new(),
    })
}

/// stdout can close before the process ends; wait for the rest of the deadline in that case.
fn child_still_running(child: &mut process::Child, end: Instant) -> io::Result<bool> {
    loop {
        if child.try_wait()?.is_some() {
            return Ok(false);
        }
        if Instant::now() >= end {
            return Ok(true);
        }
        // simple: short sleeps only in the rare case of a process that closed stdout and lives on.
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn read_in_background(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
    });
    rx
}
