//! TC-EXEC-023, 047, TC-NFR-030, 056 and `resume_all`.
use super::*;
use crate::proc::Stop;
use crate::sandbox::Refusal;
use crate::sandbox::{
    Confinement, Mechanism, Profile, SandboxBackend, SandboxStatus, Step, WriteError,
};
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::Store;
use std::sync::{mpsc, Mutex};

const BIG: usize = 16 * 1024 * 1024;
/// Asks for approval every time (FR-EXEC-08).
const ADMIN: &str = "sudo apt update";

/// Writes `BIG` bytes over a file holding "old" as agent `job_id`; returns the file's state after.
fn write_big_file(backend: &FakeBackend, runner: &Runner, ready: mpsc::Sender<()>) -> String {
    let world = World::new("big-write");
    let path = world.path("big.txt");
    std::fs::write(&path, "old").unwrap();
    let new = "x".repeat(BIG);
    let mut launcher = world.launcher(backend);
    ready.send(()).unwrap();
    let _ = runner.write_file(
        &mut launcher,
        approved_write(&path, "p-big"),
        &new,
        "writer",
    );
    let leftovers = temp_files_in(&world.ws.0);
    format!("{} temp={leftovers}", file_state(&path, "old", &new))
}

#[test]
fn fr_exec_16_tc_exec_023_emergency_stop_ends_three_agents_within_2_s() {
    let backend = FakeBackend::default();
    let runner = runner();
    let sleepers = [Sleeper::new(), Sleeper::new(), Sleeper::new()];
    let (ready, started_writing) = mpsc::channel();

    let (report, took, results, file) = std::thread::scope(|s| {
        let agents: Vec<_> = ["agent-1", "agent-2", "agent-3"]
            .iter()
            .zip(&sleepers)
            .map(|(id, sl)| run_in_background(s, &backend, &runner, sl.line(), id))
            .collect();
        wait_for_started(&runner, 3);
        let writer = s.spawn(|| write_big_file(&backend, &runner, ready));
        started_writing.recv().unwrap();
        let started = Instant::now();
        let report = runner.emergency_stop();
        let results: Vec<_> = agents.into_iter().map(|a| a.join().unwrap()).collect();
        let took = started.elapsed();
        (report, took, results, writer.join().unwrap())
    });

    assert!(took < TWO_SECONDS, "took {took:?}");
    assert_eq!((report.stopped_runs, report.still_running), (3, 0));
    assert!(results
        .iter()
        .all(|r| matches!(r, Err(ExecError::CutShort(None)))));
    assert_eq!(sleepers.iter().map(Sleeper::left_running).sum::<usize>(), 0);
    assert!(file == "old temp=0" || file == "whole temp=0", "{file}");
}

#[test]
fn fr_exec_16_tc_exec_047_stop_pressed_on_another_screen_ends_the_hung_command() {
    let backend = FakeBackend::default();
    let runner = runner();
    let sleeper = Sleeper::new();
    let wired = include_str!("../../lib.rs");

    let result = std::thread::scope(|s| {
        let hung = run_in_background(s, &backend, &runner, sleeper.line(), "job-1");
        wait_for_started(&runner, 1);
        s.spawn(|| runner.emergency_stop()).join().unwrap();
        hung.join().unwrap()
    });

    assert!(matches!(result, Err(ExecError::CutShort(None))));
    assert!(runner.processes().is_empty());
    assert_eq!(sleeper.left_running(), 0);
    assert!(wired.contains("proc::command::emergency_stop"));
    assert!(wired.contains("proc::command::resume_all"));
}

#[test]
fn nfr_rel_06_tc_nfr_030_emergency_stop_mid_write_leaves_the_file_old_or_whole() {
    let backend = FakeBackend::default();
    let runner = runner();
    let (ready, started_writing) = mpsc::channel();

    let file = std::thread::scope(|s| {
        let writer = s.spawn(|| write_big_file(&backend, &runner, ready));
        started_writing.recv().unwrap();
        std::thread::sleep(Duration::from_millis(5));
        runner.emergency_stop();
        writer.join().unwrap()
    });

    assert!(file == "old temp=0" || file == "whole temp=0", "{file}");
}

/// Set only in the child process that `..._killed_mid_write_...` starts and kills.
const KILL_ME_WHILE_WRITING: &str = "LITE_CODE_TEST_KILL_ME_WHILE_WRITING";

#[test]
#[ignore = "helper: the child process of the killed-mid-write test"]
fn helper_writes_a_big_file_until_killed() {
    let Some(target) = std::env::var_os(KILL_ME_WHILE_WRITING) else {
        return;
    };
    write_whole(Path::new(&target), &vec![b'x'; 4 * BIG]).unwrap();
}

/// A crash or kill leaves the old file; the next write clears the dead writer's temp file.
#[test]
fn nfr_rel_06_tc_nfr_030_writer_killed_mid_write_leaves_the_old_file_and_no_temp_file() {
    let world = World::new("killed-write");
    let path = world.path("big.txt");
    std::fs::write(&path, "old").unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "proc::tests::stop::helper_writes_a_big_file_until_killed",
        ])
        .args(["--ignored", "--test-threads=1"])
        .env(KILL_ME_WHILE_WRITING, &path)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let end = Instant::now() + MAX_WAIT;
    while temp_files_in(&world.ws.0) == 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(1));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let after_kill = std::fs::read(&path).unwrap();

    write_whole(&path, b"new").unwrap();

    assert!(after_kill == b"old" || after_kill.len() == 4 * BIG);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(temp_files_in(&world.ws.0), 0);
}

#[test]
fn nfr_rel_06_tc_nfr_056_emergency_stop_with_one_agent_within_2_s() {
    let world = World::new("nfr-056");
    let backend = FakeBackend::default();
    let runner = runner();
    let sleeper = Sleeper::new();

    let (took, result) = std::thread::scope(|s| {
        let hung = run_in_background(s, &backend, &runner, sleeper.line(), "job-1");
        wait_for_started(&runner, 1);
        let started = Instant::now();
        runner.emergency_stop();
        let result = hung.join().unwrap();
        (started.elapsed(), result)
    });
    let spawned = backend.spawns.lock().unwrap().len();
    let mut launcher = world.launcher(&backend);
    let mut answer_open_approval = || {
        runner.run_command(
            &mut launcher,
            approved(ADMIN, "p-open"),
            &spec(&world, QUICK, MAX_WAIT),
            "job-2",
        )
    };
    let open_request = answer_open_approval();
    runner.resume_all();
    let after_resume = answer_open_approval();

    assert!(took < TWO_SECONDS, "took {took:?}");
    assert!(matches!(result, Err(ExecError::CutShort(None))));
    assert_eq!(sleeper.left_running(), 0);
    let message = open_request.unwrap_err().message();
    assert_eq!(message.as_deref(), Some(messages::STOPPED_REQUEST));
    assert_eq!(backend.spawns.lock().unwrap().len(), spawned);
    assert!(matches!(
        after_resume,
        Err(ExecError::Refused(Refusal::NotApproved))
    ));
}

#[test]
fn fr_exec_16_resume_all_returns_the_stopped_jobs_and_lets_work_run_again() {
    let world = World::new("resume-all");
    let backend = FakeBackend::default();
    let runner = runner();
    let sleeper = Sleeper::new();

    std::thread::scope(|s| {
        let hung = run_in_background(s, &backend, &runner, sleeper.line(), "job-1");
        wait_for_started(&runner, 1);
        runner.emergency_stop();
        let _ = hung.join();
    });
    let resumed = runner.resume_all();
    let mut launcher = world.launcher(&backend);
    let next = runner.run_command(
        &mut launcher,
        approved(QUICK, "p-next"),
        &spec(&world, QUICK, MAX_WAIT),
        "job-1",
    );

    assert_eq!(resumed, ["job-1"]);
    assert!(next.is_ok());
}

#[test]
fn uc_exec_040_stop_and_resume_are_audited_as_the_user() {
    let db = TempDir::new("stop-audit");
    let audit = Mutex::new(Store::open(&db.db(), &MemoryStore::default()).unwrap());
    let runner = runner();

    command::stop_all(&runner, &Default::default(), Some(&audit)).unwrap();
    command::resume(&runner, Some(&audit)).unwrap();

    let rows = audit.lock().unwrap().audit_events().unwrap();
    let seen: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.category.as_str(),
                r.actor_type.as_str(),
                r.action.as_str(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("emergency_stop", "user", "emergency_stop"),
            ("emergency_stop", "user", "resume_all")
        ]
    );
}

#[test]
fn uc_exec_040_stop_still_holds_when_the_audit_log_is_not_open() {
    let backend = FakeBackend::default();
    let world = World::new("stop-no-audit");
    let runner = runner();

    let stopped = command::stop_all(&runner, &Default::default(), None);
    let next = runner.run_command(
        &mut world.launcher(&backend),
        approved(QUICK, "p-next"),
        &spec(&world, QUICK, MAX_WAIT),
        "job-1",
    );

    assert!(stopped.unwrap_err().starts_with(messages::STOPPED_ALL_DONE));
    assert!(matches!(next, Err(ExecError::Halted)));
}

/// A backend whose run fails after the command has started, as a failed scan after it does.
struct BreaksAfterStart(FakeBackend);

impl SandboxBackend for BreaksAfterStart {
    fn mechanism(&self) -> Option<Mechanism> {
        self.0.mechanism()
    }
    fn status(&self) -> SandboxStatus {
        self.0.status()
    }
    fn spawn_stoppable(
        &self,
        command: &CommandSpec,
        profile: &Profile,
        confinement: Confinement,
        stop: &Stop,
    ) -> std::io::Result<Run> {
        self.0
            .spawn_stoppable(command, profile, confinement, stop)?;
        Err(std::io::Error::other("the scan after the run failed"))
    }
    fn write_file(&self, path: &Path, text: &str, profile: &Profile) -> Result<(), WriteError> {
        self.0.write_file(path, text, profile)
    }
    fn probe(&self, steps: &[Step], profile: &Profile, c: Confinement) -> std::io::Result<Run> {
        self.0.probe(steps, profile, c)
    }
}

#[test]
fn r2_a_run_that_fails_after_it_started_is_cut_short_not_refused() {
    let world = World::new("cut-broke");
    let backend = BreaksAfterStart(FakeBackend::default());
    let runner = runner();
    let mut launcher = world.launcher(&backend);

    let result = runner.run_command(
        &mut launcher,
        approved(QUICK, "p-broke"),
        &spec(&world, QUICK, MAX_WAIT),
        "job-1",
    );

    assert!(
        matches!(result, Err(ExecError::CutShort(Some(_)))),
        "{result:?}"
    );
}
