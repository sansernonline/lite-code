use super::*;

#[test]
fn fr_sbx_03_tc_sbx_003_on_by_default_off_only_after_confirming_and_never_when_the_org_locks_it() {
    let mut user = SandboxSwitch::new(OrgPolicy::UserMayDisable);
    let mut org = SandboxSwitch::new(OrgPolicy::AlwaysOn);

    let unconfirmed = user.disable_once("ok", PENDING);
    let locked = org.disable_once(messages::DISABLE_CONFIRM, PENDING);

    assert_eq!(
        (
            user.is_enabled(),
            unconfirmed.map_err(|e| e.message()),
            locked.map_err(|e| e.message())
        ),
        (
            true,
            Err(messages::DISABLE_WARNING),
            Err(messages::ORG_LOCKED)
        )
    );
    assert_eq!(
        messages::DISABLE_WARNING,
        "คำสั่งถัดไป 1 คำสั่งจะรันโดยไม่มีกล่องจำกัดสิทธิ์: เขียนไฟล์ได้ทุกที่ที่บัญชีของคุณเขียนได้ และต่อเครือข่ายได้ทุกโดเมน · คำสั่งต่อจากนั้นกลับเข้ากล่องเอง"
    );
    assert!(org.is_enabled());
}

#[test]
fn fr_sbx_03_tc_sbx_014_disabling_covers_one_command_is_audited_and_turns_back_on_by_itself() {
    let world = World::new("tc014");
    let fake = FakeBackend::default();
    let mut launcher = world.launcher(&fake);
    let list = || probe(vec![Step::List(world.ws.0.clone())]);
    let on_at_start = launcher.sandbox_enabled();

    launcher
        .disable_once(messages::DISABLE_CONFIRM, PENDING)
        .unwrap();
    let off_for_next = !launcher.sandbox_enabled();
    launcher.run(&job("ls"), &list()).unwrap();
    launcher.run(&job("ls"), &list()).unwrap();

    assert!(on_at_start && off_for_next && launcher.sandbox_enabled());
    assert_eq!(
        *fake.spawns.lock().unwrap(),
        [Confinement::WaivedOnce, Confinement::Enforced]
    );
    let rows = world.store.audit_events().unwrap();
    let disabled: Vec<&str> = rows
        .iter()
        .filter(|r| r.category == "sandbox_disabled")
        .map(|r| r.action.as_str())
        .collect();
    assert_eq!(
        disabled,
        ["disable_once_confirmed", "ran_without_sandbox_once"]
    );
}

#[test]
fn fr_sbx_03_a_waiver_covers_only_the_command_it_was_confirmed_for() {
    let world = World::new("waiver");
    let fake = FakeBackend::default();
    let mut launcher = world.launcher(&fake);
    launcher
        .disable_once(messages::DISABLE_CONFIRM, "pending-other")
        .unwrap();

    launcher.run(&job("ls"), &probe(vec![])).unwrap();
    launcher
        .disable_once(messages::DISABLE_CONFIRM, PENDING)
        .unwrap();
    let refused = launcher.run(&job("rm -rf /"), &probe(vec![]));
    launcher.run(&job("ls"), &probe(vec![])).unwrap();

    assert!(matches!(refused, Err(Refusal::DeniedAtRun)));
    assert_eq!(
        *fake.spawns.lock().unwrap(),
        [Confinement::Enforced, Confinement::Enforced]
    );
}

#[test]
fn fr_sbx_03_the_bare_run_is_audited_before_the_process_starts() {
    let world = World::new("waiveaudit");
    let fake = FakeBackend::default();
    let mut launcher = world.launcher(&fake);
    launcher
        .disable_once(messages::DISABLE_CONFIRM, PENDING)
        .unwrap();
    let cannot_start = Work::Command(CommandSpec {
        argv: vec![],
        cwd: world.ws.0.clone(),
        deadline: std::time::Duration::from_secs(5),
    });

    let ran = launcher.run(&job("ls"), &cannot_start);

    assert!(matches!(ran, Err(Refusal::Io(_))));
    let rows = world.store.audit_events().unwrap();
    assert!(rows.iter().any(|r| r.action == "ran_without_sandbox_once"));
}

#[test]
fn fr_sbx_03_the_launcher_obeys_the_org_policy_it_is_given() {
    let world = World::new("orglock");
    let fake = FakeBackend::default();
    let gate = Gate {
        store: &world.store,
        policy: &world.policy,
    };
    let mut launcher = Launcher::new(&fake, gate, world.profile(), OrgPolicy::AlwaysOn);

    let refused = launcher.disable_once(messages::DISABLE_CONFIRM, PENDING);

    assert!(matches!(
        refused,
        Err(Refusal::Disable(DisableRefused::OrgLocked))
    ));
    assert!(launcher.sandbox_enabled());
}
