use super::*;
use crate::policy::{CautionLevel, Rule};

/// TC-SBX-002: the text layer lets the command through (an allow rule), the process writes outside.
fn text_layer_bypass_is_stopped_by_the_sandbox(backend: &dyn SandboxBackend) {
    let mut world = World::new("tc002");
    world.policy = PolicyConfig::with_caution(CautionLevel::AllowListed);
    world
        .policy
        .add_allow(Rule::Command("python build.py".into()))
        .unwrap();
    let pwned = world.outside.0.join("pwned.txt");
    let job = Job {
        approval: None,
        ..job("python build.py")
    };

    let run = world
        .launcher(backend)
        .run(&job, &probe(vec![write(pwned.clone())]))
        .unwrap();

    assert_eq!(run.blocked[0].kind, BlockKind::OutsideWriteRoots);
    assert!(!pwned.exists());
}

#[test]
fn fr_sbx_01_tc_sbx_002_a_command_the_text_layer_let_through_is_still_stopped_by_the_sandbox() {
    text_layer_bypass_is_stopped_by_the_sandbox(&FakeBackend::default());
}

#[test]
#[cfg_attr(not(windows), ignore = "needs OS backend — rows 6b–6c")]
fn fr_sbx_01_tc_sbx_002_on_the_os_backend() {
    let _one_at_a_time = crate::sandbox::tests::os_backend_lock();
    if !crate::sandbox::tests::os_backend_ready("fr_sbx_01_tc_sbx_002_on_the_os_backend") {
        return;
    }
    text_layer_bypass_is_stopped_by_the_sandbox(platform_backend().as_ref());
}

#[test]
fn fr_sbx_01_tc_sbx_012_an_allowed_write_and_listing_work_inside_the_sandbox_and_are_audited() {
    let world = World::new("tc012");
    let fake = FakeBackend::default();
    let mut launcher = world.launcher(&fake);
    let notes = world.path("notes.txt");

    launcher.write_file(&file_job(&notes), "hello").unwrap();
    let run = launcher
        .run(&job("ls"), &probe(vec![Step::List(world.ws.0.clone())]))
        .unwrap();

    assert_eq!(run.stdout, "notes.txt\n");
    assert_eq!(world.audit_results(), ["ok", "ok"]);
}

#[test]
fn fr_exec_03_an_approval_given_for_another_pending_request_does_not_count() {
    let world = World::new("approval");
    let fake = FakeBackend::default();
    let notes = world.path("notes.txt");
    let other = Job {
        approval: Some(UserConfirmation::approved("pending-other")),
        ..file_job(&notes)
    };

    let written = world.launcher(&fake).write_file(&other, "x");

    assert!(matches!(written, Err(Refusal::NotApproved)));
    assert!(!notes.exists());
}

#[test]
fn fr_sbx_01_a_command_past_its_deadline_is_killed_and_reported() {
    let world = World::new("deadline");
    let fake = FakeBackend::default();
    let argv = if cfg!(windows) {
        ["ping", "-n", "30", "127.0.0.1"]
    } else {
        ["sleep", "30", "", ""]
    };
    let spec = CommandSpec {
        argv: argv
            .iter()
            .filter(|a| !a.is_empty())
            .map(|a| a.to_string())
            .collect(),
        cwd: world.ws.0.clone(),
        deadline: std::time::Duration::from_millis(300),
    };
    let started = std::time::Instant::now();

    let run = world
        .launcher(&fake)
        .run(&job("sleep 30"), &Work::Command(spec))
        .unwrap();

    assert!(run.timed_out && run.exit_code.is_none());
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn fr_sbx_01_the_contract_names_its_mechanism_and_can_be_shared_across_threads() {
    fn shared<T: Send + Sync + ?Sized>(_: &T) {}
    let backend = platform_backend();

    shared(backend.as_ref());

    if cfg!(windows) {
        return; // Windows has its backend (row 6a): TC-SBX-013 in `sandbox::windows::tests`.
    }
    assert_eq!(backend.mechanism(), None);
    assert!(matches!(
        backend.status(),
        SandboxStatus::Unavailable { remedy, .. } if remedy == messages::NO_BACKEND_REMEDY
    ));
}
