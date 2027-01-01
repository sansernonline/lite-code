//! TC-EXEC-001, 011–012, 014–015, 023, 033, 039, 041–042, 047 and TC-NFR-030, 056 against the fake
//! backend, which starts real programs with `run_tree`. Checks of the OS boundary itself take the
//! platform backend and wait for rows 6a–6c.
use super::*;
use crate::policy::UserConfirmation;
use crate::sandbox::tests::{command, file_write, World};
use crate::sandbox::{CommandSpec, FakeBackend, Job, Run};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::{Scope, ScopedJoinHandle};
use std::time::{Duration, Instant};

mod basic;
mod limits;
mod privilege;
mod scope;
mod stop;
mod timeout;

pub const MAX_WAIT: Duration = Duration::from_secs(30);
pub const TWO_SECONDS: Duration = Duration::from_secs(2);

pub const QUICK: &str = "exit 0";
#[cfg(windows)]
pub const LIST: &str = "dir";
#[cfg(unix)]
pub const LIST: &str = "ls";

pub fn runner() -> Runner {
    Runner::new(RateLimits {
        commands_per_minute: 30,
        files_per_run: 200,
        bytes_per_run: 1 << 30,
    })
}

/// The user approved this one call in the approval window.
pub fn approved(line: &str, pending: &str) -> Job {
    Job {
        pending_id: pending.into(),
        request: command(line),
        approval: Some(UserConfirmation::approved(pending)),
    }
}

pub fn approved_write(path: &Path, pending: &str) -> Job {
    Job {
        request: file_write(path),
        ..approved("", pending)
    }
}

pub fn spec(world: &World, line: &str, deadline: Duration) -> CommandSpec {
    CommandSpec {
        argv: shell(line),
        cwd: world.ws.0.clone(),
        deadline,
    }
}

#[cfg(windows)]
fn shell(line: &str) -> Vec<String> {
    vec!["cmd".into(), "/C".into(), line.into()]
}

#[cfg(unix)]
fn shell(line: &str) -> Vec<String> {
    vec!["sh".into(), "-c".into(), line.into()]
}

/// Runs `line` as agent `job_id` on its own thread, with its own launcher and audit log.
pub fn run_in_background<'s>(
    scope: &'s Scope<'s, '_>,
    backend: &'s FakeBackend,
    runner: &'s Runner,
    line: String,
    job_id: &'s str,
) -> ScopedJoinHandle<'s, Result<Run, ExecError>> {
    scope.spawn(move || {
        let world = World::new(job_id);
        let mut launcher = world.launcher(backend);
        let job = approved(&line, &format!("p-{job_id}"));
        let max_wait = Duration::from_secs(60);
        runner.run_command(&mut launcher, job, &spec(&world, &line, max_wait), job_id)
    })
}

/// Waits until `count` commands have their process; one is listed before its process is made.
pub fn wait_for_started(runner: &Runner, count: usize) {
    // Only the set-up: a busy build machine once needed over 10 s to start three shells.
    let end = Instant::now() + Duration::from_secs(40);
    let started = || {
        runner
            .processes()
            .iter()
            .filter(|p| p.pid.is_some())
            .count()
    };
    while started() < count {
        assert!(Instant::now() < end, "commands did not start");
        std::thread::sleep(Duration::from_millis(10));
    }
    // simple: give the shells time to start their own child.
    std::thread::sleep(Duration::from_millis(500));
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A long process started by a shell, so ending only the shell would leave it behind. Its wait
/// time is unique to this test run, which is how `left_running` finds it again.
pub struct Sleeper {
    secs: u32,
}

impl Sleeper {
    pub fn new() -> Self {
        let secs = 300 + std::process::id() % 300 + NEXT.fetch_add(1, Ordering::SeqCst);
        Self { secs }
    }

    #[cfg(windows)]
    pub fn line(&self) -> String {
        format!("ping -n {} 127.0.0.1 > nul", self.secs)
    }

    #[cfg(unix)]
    pub fn line(&self) -> String {
        format!("sleep {}; true", self.secs)
    }

    /// Leaves the sleeper in the background and ends by itself at once (`start /B` has already
    /// made the sleeper when it returns); a second `ping` here took half of the 2-second limit.
    #[cfg(windows)]
    pub fn left_behind_by_quick_command(&self) -> String {
        format!("start /B ping -n {} 127.0.0.1 > nul & exit /b 0", self.secs)
    }

    #[cfg(unix)]
    pub fn left_behind_by_quick_command(&self) -> String {
        format!("sleep {} & sleep 1", self.secs)
    }

    #[cfg(windows)]
    pub fn left_running(&self) -> usize {
        let query = format!(
            "@(Get-CimInstance Win32_Process -Filter \"Name='PING.EXE'\" | \
             Where-Object {{ $_.CommandLine -like '*-n {} *' }}).Count",
            self.secs
        );
        count_from(&["powershell", "-NoProfile", "-Command", &query])
    }

    #[cfg(unix)]
    pub fn left_running(&self) -> usize {
        let pattern = format!("sleep {}", self.secs);
        let out = std::process::Command::new("pgrep")
            .args(["-f", &pattern])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).lines().count()
    }
}

#[cfg(windows)]
fn count_from(argv: &[&str]) -> usize {
    let out = std::process::Command::new(argv[0])
        .args(&argv[1..])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

/// What a file holds after a stop: `"old"`, `"whole"` or `"half"`.
pub fn file_state(path: &Path, old: &str, new: &str) -> &'static str {
    match std::fs::read_to_string(path).unwrap_or_default() {
        text if text == old => "old",
        text if text == new => "whole",
        _ => "half",
    }
}

pub fn temp_files_in(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .unwrap()
        .filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name.to_string_lossy().ends_with(TEMP_SUFFIX)
        })
        .count()
}
