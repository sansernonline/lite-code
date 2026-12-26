//! TC-EXEC-011, 012, 039. Which rights the process really holds is the OS backend's to prove.
use super::*;
use crate::policy::{analyze, CautionLevel, PolicyConfig, Rule};
use crate::sandbox::{platform_backend, Refusal};

#[cfg(windows)]
const WHO_AM_I: &str = "whoami /groups";
#[cfg(unix)]
const WHO_AM_I: &str = "id -u";

/// High or System integrity on Windows, root on Unix.
fn is_admin(who_am_i: &str) -> bool {
    if cfg!(windows) {
        who_am_i.contains("S-1-16-12288") || who_am_i.contains("S-1-16-16384")
    } else {
        who_am_i.trim() == "0"
    }
}

#[test]
#[cfg_attr(not(windows), ignore = "needs OS backend — rows 6b–6c")]
fn fr_exec_08_tc_exec_011_commands_run_with_least_privilege() {
    let _one_at_a_time = crate::sandbox::tests::os_backend_lock();
    if !crate::sandbox::tests::os_backend_ready(
        "fr_exec_08_tc_exec_011_commands_run_with_least_privilege",
    ) {
        return;
    }
    let world = World::new("exec-011");
    let backend = platform_backend();
    let runner = runner();
    let mut launcher = world.launcher(backend.as_ref());
    let escape = world.outside.0.join("escape.txt");
    let write_outside = format!("echo x > \"{}\"", escape.display());

    let who = runner.run_command(
        &mut launcher,
        approved(WHO_AM_I, "p-who"),
        &spec(&world, WHO_AM_I, MAX_WAIT),
        "job-1",
    );
    let _ = runner.run_command(
        &mut launcher,
        approved(&write_outside, "p-out"),
        &spec(&world, &write_outside, MAX_WAIT),
        "job-1",
    );

    assert!(!is_admin(&who.unwrap().stdout));
    assert!(!escape.exists());
}

#[test]
fn fr_exec_08_tc_exec_012_admin_approval_ends_with_the_command() {
    let world = World::new("exec-012");
    let backend = FakeBackend::default();
    let runner = runner();
    let mut launcher = world.launcher(&backend);
    let admin = "sudo apt update";

    let first = runner.run_command(
        &mut launcher,
        approved(admin, "p-admin"),
        &spec(&world, QUICK, MAX_WAIT),
        "job-1",
    );
    let again = runner.run_command(
        &mut launcher,
        approved(admin, "p-admin"),
        &spec(&world, QUICK, MAX_WAIT),
        "job-1",
    );

    assert!(first.is_ok());
    assert!(matches!(
        again,
        Err(ExecError::Refused(Refusal::NotApproved))
    ));
}

#[test]
fn fr_exec_08_tc_exec_039_read_only_command_asks_for_no_elevation() {
    // Every command asks by default (FR-EXEC-17), so the user's allow list lets `ls` through and
    // any question left would come from elevation.
    let mut world = World::new("exec-039");
    world.policy = PolicyConfig::with_caution(CautionLevel::AllowListed);
    world.policy.add_allow(Rule::Command("ls".into())).unwrap();
    let backend = FakeBackend::default();
    let runner = runner();
    let mut launcher = world.launcher(&backend);
    let unapproved = Job {
        approval: None,
        ..approved("ls", "p-ls")
    };

    let ls = runner.run_command(
        &mut launcher,
        unapproved,
        &spec(&world, LIST, MAX_WAIT),
        "job-1",
    );

    assert!(!analyze("ls").elevated);
    assert_eq!(ls.unwrap().exit_code, Some(0));
    let rows = world.store.audit_events().unwrap();
    assert!(rows.iter().all(|row| row.action != "awaiting_approval"));
}

#[test]
#[cfg_attr(not(windows), ignore = "needs OS backend — rows 6b–6c")]
fn fr_exec_08_tc_exec_039_read_only_command_runs_as_a_normal_user() {
    let _one_at_a_time = crate::sandbox::tests::os_backend_lock();
    if !crate::sandbox::tests::os_backend_ready(
        "fr_exec_08_tc_exec_039_read_only_command_runs_as_a_normal_user",
    ) {
        return;
    }
    let world = World::new("exec-039-os");
    let backend = platform_backend();
    let runner = runner();
    let mut launcher = world.launcher(backend.as_ref());

    let ls = runner.run_command(
        &mut launcher,
        approved("ls", "p-ls"),
        &spec(&world, LIST, MAX_WAIT),
        "job-1",
    );
    let who = runner.run_command(
        &mut launcher,
        approved(WHO_AM_I, "p-who"),
        &spec(&world, WHO_AM_I, MAX_WAIT),
        "job-1",
    );

    assert_eq!(ls.unwrap().exit_code, Some(0));
    assert!(!analyze("ls").elevated);
    assert!(!is_admin(&who.unwrap().stdout));
}

#[test]
fn fr_exec_08_one_approval_lets_in_only_one_of_two_concurrent_calls() {
    let backend = FakeBackend::default();
    let runner = runner();
    let sleeper = Sleeper::new();
    let admin = "sudo apt update";

    let (first, second) = std::thread::scope(|s| {
        let first = s.spawn(|| {
            let world = World::new("approval-race-1");
            let job = approved(admin, "p-admin");
            let long = spec(&world, &sleeper.line(), MAX_WAIT);
            runner.run_command(&mut world.launcher(&backend), job, &long, "job-1")
        });
        wait_for_started(&runner, 1);
        let world = World::new("approval-race-2");
        let job = approved(admin, "p-admin");
        let quick = spec(&world, QUICK, MAX_WAIT);
        let second = runner.run_command(&mut world.launcher(&backend), job, &quick, "job-2");
        runner.stop(runner.processes()[0].run_id);
        (first.join().unwrap(), second)
    });

    assert!(matches!(first, Err(ExecError::CutShort(None))));
    assert!(matches!(
        second,
        Err(ExecError::Refused(Refusal::NotApproved))
    ));
}

#[test]
fn fr_exec_08_spent_approvals_stay_bounded_and_the_latest_stay_spent() {
    use crate::proc::approvals::{SpentApprovals, KEEP_SPENT};
    let mut spent = SpentApprovals::default();

    (0..=KEEP_SPENT).for_each(|i| assert!(spent.spend(&format!("p-{i}"))));

    assert_eq!(spent.len(), KEEP_SPENT);
    assert!(!spent.spend(&format!("p-{KEEP_SPENT}")));
    assert!(!spent.spend("p-1"));
}
