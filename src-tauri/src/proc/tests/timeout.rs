//! TC-EXEC-014, 041 and the stop button of FR-EXEC-10.
use super::*;

#[test]
fn fr_exec_10_tc_exec_014_hung_command_ends_at_its_max_wait_with_no_child_left() {
    let world = World::new("exec-014");
    let backend = FakeBackend::default();
    let runner = runner();
    let mut launcher = world.launcher(&backend);
    let sleeper = Sleeper::new();

    let run = runner.run_command(
        &mut launcher,
        approved(&sleeper.line(), "p-hung"),
        &spec(&world, &sleeper.line(), Duration::from_secs(1)),
        "job-1",
    );

    assert!(run.unwrap().timed_out);
    assert_eq!(sleeper.left_running(), 0);
    assert!(messages::timed_out(1).starts_with("คำสั่งใช้เวลาเกิน 1 วินาที จึงถูกยุติ"));
}

#[test]
fn fr_exec_10_tc_exec_041_command_that_ends_in_time_is_not_killed_and_leaves_nothing() {
    let _one_at_a_time = crate::sandbox::tests::os_backend_lock();
    let world = World::new("exec-041");
    let backend = FakeBackend::default();
    let runner = runner();
    let mut launcher = world.launcher(&backend);
    let sleeper = Sleeper::new();
    let line = sleeper.left_behind_by_quick_command();
    let started = Instant::now();

    let run = runner
        .run_command(
            &mut launcher,
            approved(&line, "p-quick"),
            &spec(&world, &line, MAX_WAIT),
            "job-1",
        )
        .unwrap();
    let took = started.elapsed();

    assert!(!run.timed_out);
    assert_eq!(run.exit_code, Some(0));
    assert!(took <= TWO_SECONDS, "took {took:?}");
    assert_eq!(sleeper.left_running(), 0);
}

#[test]
fn fr_exec_10_stop_button_ends_one_command_tree_within_2_s() {
    let backend = FakeBackend::default();
    let runner = runner();
    let sleeper = Sleeper::new();

    let (took, result) = std::thread::scope(|s| {
        let running = run_in_background(s, &backend, &runner, sleeper.line(), "job-1");
        wait_for_started(&runner, 1);
        let started = Instant::now();
        runner.stop(runner.processes()[0].run_id);
        let result = running.join().unwrap();
        (started.elapsed(), result)
    });

    assert!(took < TWO_SECONDS, "took {took:?}");
    assert!(matches!(result, Err(ExecError::CutShort(None))));
    assert_eq!(sleeper.left_running(), 0);
}
