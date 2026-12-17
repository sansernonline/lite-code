//! TC-EXEC-015, 042 and the byte cap of FR-EXEC-11.
use super::*;

#[test]
fn fr_exec_11_tc_exec_015_limits_stop_the_work_and_say_why() {
    let world = World::new("exec-015");
    let backend = FakeBackend::default();
    let runner = runner();
    let mut launcher = world.launcher(&backend);

    let commands: Vec<_> = (0..31)
        .map(|i| {
            let job = approved(QUICK, &format!("p-cmd-{i}"));
            runner.run_command(&mut launcher, job, &spec(&world, QUICK, MAX_WAIT), "job-1")
        })
        .collect();
    let writes: Vec<_> = (0..201)
        .map(|i| {
            let job = approved_write(&world.path(&format!("f{i}.txt")), &format!("p-w-{i}"));
            runner.write_file(&mut launcher, job, "x", "job-1")
        })
        .collect();

    assert!(commands[..30].iter().all(Result::is_ok));
    assert!(matches!(
        commands[30],
        Err(ExecError::RateLimited(Limit::CommandsPerMinute(30)))
    ));
    assert!(writes[..200].iter().all(Result::is_ok));
    assert!(matches!(
        writes[200],
        Err(ExecError::RateLimited(Limit::FilesPerRun(200)))
    ));
    let why = commands[30].as_ref().unwrap_err().message().unwrap();
    assert!(why.contains("30 คำสั่งต่อนาที"), "{why}");
    assert!(!world.path("f200.txt").exists());
}

#[test]
fn fr_exec_11_tc_exec_042_ten_commands_under_the_cap_all_run() {
    let world = World::new("exec-042");
    let backend = FakeBackend::default();
    let runner = runner();
    let mut launcher = world.launcher(&backend);

    let results: Vec<_> = (0..10)
        .map(|i| {
            let job = approved(LIST, &format!("p-ls-{i}"));
            runner.run_command(&mut launcher, job, &spec(&world, LIST, MAX_WAIT), "job-1")
        })
        .collect();

    let throttled = results
        .iter()
        .filter(|r| matches!(r, Err(ExecError::RateLimited(_))))
        .count();
    assert_eq!(throttled, 0);
    assert!(results
        .iter()
        .all(|r| r.as_ref().is_ok_and(|run| run.exit_code == Some(0))));
}

#[test]
fn fr_exec_11_bytes_written_per_run_cap_stops_the_write() {
    let world = World::new("exec-bytes");
    let backend = FakeBackend::default();
    let runner = Runner::new(RateLimits {
        bytes_per_run: 10,
        ..RateLimits::default()
    });
    let mut launcher = world.launcher(&backend);
    let second = world.path("b.txt");

    let first = runner.write_file(
        &mut launcher,
        approved_write(&world.path("a.txt"), "p-a"),
        "12345678",
        "job-1",
    );
    let over = runner.write_file(
        &mut launcher,
        approved_write(&second, "p-b"),
        "abc",
        "job-1",
    );

    assert!(first.is_ok());
    assert!(matches!(
        over,
        Err(ExecError::RateLimited(Limit::BytesPerRun(10)))
    ));
    assert!(!second.exists());
}
