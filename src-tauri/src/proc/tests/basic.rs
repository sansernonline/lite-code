//! TC-EXEC-033.
use super::*;

#[test]
fn fr_exec_01_tc_exec_033_runs_echo_writes_and_reads_a_file_and_lists_processes() {
    let world = World::new("exec-033");
    let backend = FakeBackend::default();
    let runner = runner();
    let mut launcher = world.launcher(&backend);
    let note = world.path("note.txt");
    let sleeper = Sleeper::new();

    let echo = runner.run_command(
        &mut launcher,
        approved("echo hello", "p-echo"),
        &spec(&world, "echo hello", MAX_WAIT),
        "job-1",
    );
    let wrote = runner.write_file(
        &mut launcher,
        approved_write(&note, "p-note"),
        "ok",
        "job-1",
    );
    let (listed, listed_run) = std::thread::scope(|s| {
        let running = run_in_background(s, &backend, &runner, sleeper.line(), "job-2");
        wait_for_started(&runner, 1);
        let listed = runner.processes();
        runner.stop(listed[0].run_id);
        (listed, running.join().unwrap())
    });

    assert_eq!(echo.unwrap().stdout.trim(), "hello");
    assert!(wrote.is_ok());
    assert_eq!(std::fs::read_to_string(&note).unwrap(), "ok");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].command, sleeper.line());
    assert!(listed[0].pid.is_some());
    assert!(matches!(listed_run, Err(ExecError::CutShort(None))));
}
