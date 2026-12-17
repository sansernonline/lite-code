use super::*;

const CAUSE: &str = "ไม่พบ bubblewrap บนเครื่องนี้";

#[test]
fn fr_sbx_09_tc_sbx_011_without_a_sandbox_the_app_is_read_only_says_why_and_runs_nothing() {
    let world = World::new("tc011");
    let fake = FakeBackend::unavailable(CAUSE);
    let mut launcher = world.launcher(&fake);
    let notes = world.path("notes.txt");

    let written = launcher.write_file(&file_job(&notes), "x");
    let ran = launcher.run(&job("ls"), &probe(vec![Step::List(world.ws.0.clone())]));

    let banner = launcher.mode().banner().unwrap();
    assert!(banner.starts_with(messages::READ_ONLY_BANNER));
    assert!(banner.contains(CAUSE) && banner.contains(REMEDY));
    assert!(matches!(written, Err(Refusal::ReadOnly(m)) if m == messages::WRITE_READ_ONLY));
    assert!(matches!(ran, Err(Refusal::ReadOnly(m)) if m == messages::RUN_READ_ONLY));
    assert!(!notes.exists() && fake.spawns.lock().unwrap().is_empty());
}

#[test]
fn fr_sbx_09_tc_sbx_019_once_the_cause_is_fixed_and_the_app_restarts_it_works_normally() {
    let world = World::new("tc019");
    let broken = FakeBackend::unavailable(CAUSE);
    let fixed = FakeBackend::default();
    let was_read_only = world.launcher(&broken).mode().banner().is_some();
    let mut launcher = world.launcher(&fixed);
    let notes = world.path("notes.txt");

    launcher.write_file(&file_job(&notes), "x").unwrap();
    let run = launcher
        .run(&job("ls"), &probe(vec![Step::List(world.ws.0.clone())]))
        .unwrap();

    assert!(was_read_only);
    assert_eq!(*launcher.mode(), Mode::Normal);
    assert_eq!(run.stdout, "notes.txt\n");
}
