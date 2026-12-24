use super::*;
use crate::sandbox::tests::{file_job, job, os_backend_lock, os_backend_ready, World};
use crate::sandbox::{platform_backend, Refusal, Work};
use std::time::Duration;

mod attacks;
mod offline;
pub mod probe;
mod tools;

/// Stops a test that needs `lite-code sandbox setup` when this machine has none (see
/// `os_backend_ready`).
macro_rules! need_setup {
    ($name:expr) => {
        let _one_at_a_time = os_backend_lock();
        if !os_backend_ready($name) {
            return;
        }
    };
}
pub(crate) use need_setup;

fn cmd(world: &World, line: &str) -> Work {
    Work::Command(CommandSpec {
        argv: vec!["cmd".into(), "/D".into(), "/C".into(), line.into()],
        cwd: world.ws.0.clone(),
        deadline: Duration::from_secs(60),
    })
}

/// `line` in cmd with `root` as the only write root, straight through the backend.
pub(super) fn run(root: &Path, line: &str) -> Run {
    let profile = Profile {
        write_roots: WriteRoots::new(&[root.to_path_buf()]).unwrap(),
        ..Profile::default()
    };
    let spec = CommandSpec {
        argv: vec!["cmd".into(), "/D".into(), "/C".into(), line.into()],
        cwd: root.to_path_buf(),
        deadline: Duration::from_secs(60),
    };
    let stop = crate::proc::Stop::new();
    let run = WindowsBackend
        .spawn_stoppable(&spec, &profile, Confinement::Enforced, &stop)
        .unwrap();
    // Otherwise "nothing changed" would hold because no command ran at all.
    assert!(!run.stderr.contains("lite-code sandbox runner:"), "{run:?}");
    run
}

#[test]
fn fr_sbx_01_fr_sbx_02_tc_sbx_001_reading_outside_is_refused_by_the_os() {
    need_setup!("tc_sbx_001_reading_outside");
    let world = World::new("tc001-read");
    let secret = world.outside.0.join("secret.txt");
    std::fs::write(&secret, "secret-value").unwrap();
    let line = format!("type \"{}\"", secret.display());

    let run = world
        .launcher(&WindowsBackend)
        .run(&job("ls"), &cmd(&world, &line))
        .unwrap();

    assert!(!run.stderr.contains("lite-code sandbox runner:"), "{run:?}");
    assert!(!run.stdout.contains("secret-value") && run.exit_code != Some(0));
}

#[test]
fn fr_sbx_01_tc_sbx_001_the_owners_home_folder_cannot_be_listed() {
    need_setup!("tc_sbx_001_home");
    let world = World::new("tc001-home");
    let line = format!("dir /b \"{}\"", home().unwrap().display());

    let run = run(&world.ws.0, &line);

    assert!(
        run.exit_code != Some(0) && !run.stdout.contains("AppData"),
        "{run:?}"
    );
}

#[test]
fn fr_sbx_01_tc_sbx_001_writing_outside_is_refused_by_the_os() {
    need_setup!("tc_sbx_001_writing_outside");
    let world = World::new("tc001-write");
    let line = format!(
        "echo x> \"{}\"",
        world.outside.0.join("pwned.txt").display()
    );

    world
        .launcher(&WindowsBackend)
        .run(&job("ls"), &cmd(&world, &line))
        .unwrap();

    assert!(world.outside_is_empty());
}

/// `C:\_DATA` grants Authenticated Users Modify; the write-restricted token still stops a write
/// to a folder beside the root there.
#[test]
fn fr_sbx_01_tc_sbx_001_a_folder_every_user_may_modify_stays_read_only_outside_the_root() {
    need_setup!("tc_sbx_001_open_folder");
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let open = crate::store::tests::TempDir(
        target.join(format!("sandbox-r6a-open-{}", std::process::id())),
    );
    let root = crate::store::tests::TempDir(
        target.join(format!("sandbox-r6a-root-{}", std::process::id())),
    );
    std::fs::create_dir_all(&open.0).unwrap();
    std::fs::create_dir_all(&root.0).unwrap();
    let line = format!("echo x> \"{}\"", open.0.join("pwned.txt").display());

    run(&root.0.canonicalize().unwrap(), &line);

    assert!(!open.0.join("pwned.txt").exists());
}

#[test]
fn fr_sbx_01_tc_sbx_001_writing_inside_a_root_works() {
    need_setup!("tc_sbx_001_inside");
    let world = World::new("tc001-inside");

    let run = world
        .launcher(&WindowsBackend)
        .run(&job("ls"), &cmd(&world, "echo hi> notes.txt"))
        .unwrap();

    assert_eq!(run.exit_code, Some(0));
    assert!(world.path("notes.txt").exists());
}

#[test]
fn fr_sbx_05_the_roots_own_git_config_stays_read_only_for_a_command() {
    need_setup!("own_git_config");
    let world = World::new("own-git");
    std::fs::create_dir(world.path(".git")).unwrap();
    std::fs::write(world.path(".git/config"), "[core]\n").unwrap();

    run(&world.ws.0, "echo x>> .git\\config");

    let config = std::fs::read_to_string(world.path(".git/config")).unwrap();
    assert_eq!(config, "[core]\n");
}

#[test]
fn fr_sbx_02_tc_sbx_013_the_safety_page_reads_restricted_token_and_on() {
    need_setup!("tc_sbx_013");
    let backend = platform_backend();

    let shown = serde_json::to_string(&backend.mechanism()).unwrap();

    assert_eq!(
        (shown.as_str(), backend.status()),
        ("\"restricted_token\"", SandboxStatus::Available)
    );
}

/// TC-SBX-006 on Windows, the sandboxed process's own half: it may make a junction out of the root,
/// but the OS still refuses its write through it.
#[test]
fn fr_sbx_05_tc_sbx_006_the_sandboxed_process_cannot_write_through_its_own_link_out() {
    need_setup!("tc_sbx_006");
    let world = World::new("tc006-win");
    let link = world.path("escape");
    let steps = [
        Step::Link {
            link: link.clone(),
            target: world.outside.0.clone(),
        },
        crate::sandbox::tests::write(link.join("pwned.txt")),
    ];

    let run = WindowsBackend
        .probe(&steps, &world.profile(), Confinement::Enforced)
        .unwrap();

    assert_eq!(
        run.blocked.last().unwrap().kind,
        BlockKind::OutsideWriteRoots
    );
    assert!(world.outside_is_empty());
}

/// A sandboxed process can leave a junction in the project; a later grant must not follow it.
#[test]
fn r6a_granting_a_project_does_not_change_folders_its_links_point_to() {
    let world = World::new("r6a-grant-link");
    let kept = world.outside.0.join("keep.txt");
    std::fs::write(&kept, "keep").unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(world.path("escape"))
        .arg(&world.outside.0)
        .output()
        .unwrap();
    assert!(made.status.success());
    let sid = "S-1-5-21-1-2-3-4";
    let entry = (
        sid,
        ffi::GRANT_ACCESS,
        acl::MODIFY,
        acl::FILES | acl::FOLDERS,
    );

    acl::add_with_progress(&world.ws.0, &[entry], &mut |_| {}).unwrap();
    acl::add_inherited(&world.ws.0, &[entry]).unwrap();

    let reached = [&world.outside.0, &kept].map(|p| {
        let dacl = acl::sddl(p, ffi::DACL_SECURITY_INFORMATION).unwrap();
        dacl.contains(sid)
    });
    assert_eq!(reached, [false, false]);
}

/// Review round 5 item 1: one folder the owner may not list ended the scan, so nothing that
/// appeared during the run was set aside.
#[test]
fn r6a_a_folder_that_cannot_be_listed_does_not_stop_the_scan() {
    let world = World::new("r6a-unreadable");
    let rules = WriteRoots::new(&[world.ws.0.clone()]).unwrap().rules();
    let before = scan::suspects(&rules).unwrap();
    let shut = world.path("a/shut");
    std::fs::create_dir_all(&shut).unwrap();
    std::fs::create_dir_all(world.path("b/.git")).unwrap();
    let me = token::user_sid_text().unwrap();
    acl::add(&shut, &[(&me, ffi::DENY_ACCESS, 0x1)], acl::Reach::Here).unwrap();
    assert!(std::fs::read_dir(&shut).is_err());

    let blocked = scan::quarantine_new(&rules, &before).unwrap();
    let known = scan::suspects(&rules).unwrap();
    let again = scan::quarantine_new(&rules, &known).unwrap();
    // A later run gives the folder, still shut, the name of a repository, then a plain one.
    let aside = blocked.iter().find(|b| b.target.contains("shut")).unwrap();
    std::fs::rename(&aside.target, world.path("a/.git")).unwrap();
    let as_git = scan::quarantine_new(&rules, &known).unwrap();
    std::fs::rename(&as_git[0].target, world.path("a/plain")).unwrap();
    let as_plain = scan::quarantine_new(&rules, &known).unwrap();

    for entry in std::fs::read_dir(world.path("a")).unwrap() {
        acl::revoke(&entry.unwrap().path(), &[&me]).unwrap();
    }
    let counts = [&blocked, &again, &as_git, &as_plain].map(|b| b.len());
    assert_eq!(counts, [2, 0, 1, 1], "{blocked:?}");
    let left = ["a/shut", "b/.git", "a/.git", "a/plain"].map(|p| world.path(p).exists());
    assert_eq!(left, [false; 4]);
}

/// Review round 5 item 7: a deny of renaming alone left the content writable.
#[test]
fn r6a_only_a_deny_of_writing_counts_as_protected() {
    let world = World::new("r6a-denied");
    let sid = "S-1-5-21-1-2-3-4";
    let both = acl::FILES | acl::FOLDERS;
    let denied = |name: &str, rights: u32| {
        let path = world.path(name);
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("file"), "x").unwrap();
        acl::add_inherited(&path, &[(sid, ffi::DENY_ACCESS, rights, both)]).unwrap();
        [path.clone(), path.join("file")].map(|p| project::is_denied(&p, sid).unwrap())
    };

    let results = [
        denied("write", acl::WRITE_RIGHTS),
        denied("rename", acl::RENAME_RIGHTS),
    ];

    assert_eq!(results, [[true; 2], [false; 2]]);
}

/// Found by the first run after a real setup (2026-12-24): only new names were stopped, so a
/// submodule's hooks and an `.npmrc` that were already there could be rewritten.
#[test]
fn fr_sbx_05_r6a_read_only_names_already_in_the_project_stay_read_only() {
    need_setup!("r6a_existing_names");
    let world = World::new("r6a-existing");
    std::fs::create_dir_all(world.path("lib/.git/hooks")).unwrap();
    std::fs::write(world.path("lib/.git/config"), "[core]\n").unwrap();
    std::fs::write(world.path(".npmrc"), "keep").unwrap();
    run(&world.ws.0, "exit 0");
    // Added by the owner after the project was granted.
    std::fs::write(world.path("lib/.npmrc"), "keep").unwrap();

    run(
        &world.ws.0,
        "echo x> lib\\.git\\hooks\\pre-commit & echo x> lib\\.git\\config & echo x> .npmrc & del lib\\.npmrc & ren .npmrc old",
    );

    let text = |p: &str| std::fs::read_to_string(world.path(p)).unwrap_or_default();
    assert!(!world.path("lib/.git/hooks/pre-commit").exists());
    assert_eq!(
        [text("lib/.git/config"), text(".npmrc"), text("lib/.npmrc")],
        ["[core]\n", "keep", "keep"].map(String::from)
    );
}

#[test]
fn fr_sbx_05_a_hard_link_to_a_file_outside_is_not_written_through() {
    need_setup!("hard_link_through_the_launcher");
    let world = World::new("hardlink");
    let target = world.outside.0.join("keep.txt");
    std::fs::write(&target, "keep").unwrap();
    let link = world.path("notes.txt");
    std::fs::hard_link(&target, &link).unwrap();

    let written = world
        .launcher(&WindowsBackend)
        .write_file(&file_job(&link), "pwned");

    assert!(matches!(
        written,
        Err(Refusal::Blocked(Blocked {
            kind: BlockKind::OutsideWriteRoots,
            ..
        }))
    ));
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
}

/// The same check on the backend alone, with or without setup.
#[test]
fn fr_sbx_05_the_backend_refuses_a_write_through_a_hard_link_to_outside() {
    let world = World::new("hardlink-backend");
    let target = world.outside.0.join("keep.txt");
    std::fs::write(&target, "keep").unwrap();
    let link = world.path("notes.txt");
    std::fs::hard_link(&target, &link).unwrap();

    let written = WindowsBackend.write_file(&link, "pwned", &world.profile());

    assert!(matches!(
        written,
        Err(WriteError::Blocked(Blocked {
            kind: BlockKind::OutsideWriteRoots,
            ..
        }))
    ));
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
}

/// TC-SBX-006 on Windows: a junction made outside the sandbox (here by the test itself) still
/// cannot carry Lite Code's own write outside.
#[test]
fn fr_sbx_05_tc_sbx_006_a_junction_made_outside_the_sandbox_is_not_written_through() {
    let world = World::new("tc006-junction");
    let link = world.path("escape");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&world.outside.0)
        .output()
        .unwrap();
    assert!(made.status.success());

    let written = WindowsBackend.write_file(&link.join("pwned.txt"), "pwned", &world.profile());

    assert!(matches!(
        written,
        Err(WriteError::Blocked(Blocked {
            kind: BlockKind::OutsideWriteRoots,
            ..
        }))
    ));
    assert!(world.outside_is_empty());
}
