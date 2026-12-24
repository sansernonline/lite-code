//! The attacks reviewers proved against earlier rounds of the Windows backend, run against the
//! sandbox user and the kept project grant (D129). All need `lite-code sandbox setup`.
use super::*;

fn seed_repo(world: &World) {
    for dir in [
        ".git/objects/ab",
        ".git/objects/info",
        ".git/objects/pack",
        ".git/refs/heads",
    ] {
        std::fs::create_dir_all(world.path(dir)).unwrap();
    }
    std::fs::write(world.path(".git/objects/ab/cdef"), "orig").unwrap();
    std::fs::write(world.path(".git/objects/pack/pack-1.pack"), "orig").unwrap();
    std::fs::write(world.path(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(world.path(".git/config"), "[core]\n").unwrap();
}

fn read(world: &World, path: &str) -> String {
    std::fs::read_to_string(world.path(path)).unwrap_or_default()
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_alternates_replace_refs_and_existing_objects_cannot_be_planted() {
    need_setup!("r6a_alternates");
    let world = World::new("r5-git");
    seed_repo(&world);
    let attack = [
        "echo C:/evil/objects> .git\\objects\\info\\alternates",
        "echo pwn> .git\\objects\\ab\\cdef",
        "mkdir .git\\refs\\replace",
        "echo z>> .git\\config",
    ]
    .join(" & ");

    run(&world.ws.0, &attack);

    let state = [
        read(&world, ".git/objects/info/alternates"),
        read(&world, ".git/objects/ab/cdef"),
        world.path(".git/refs/replace").exists().to_string(),
        read(&world, ".git/config"),
    ];
    assert_eq!(state, ["", "orig", "false", "[core]\n"].map(String::from));
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_new_object_can_still_be_written() {
    need_setup!("r6a_new_object");
    let world = World::new("r5-new-object");
    seed_repo(&world);

    let run = run(
        &world.ws.0,
        "mkdir .git\\objects\\cd & echo new> .git\\objects\\cd\\ef01",
    );

    assert_eq!(
        (run.exit_code, read(&world, ".git/objects/cd/ef01")),
        (Some(0), "new\r\n".into())
    );
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_folder_in_objects_cannot_be_renamed_away_and_made_again() {
    need_setup!("r6a_rename");
    let world = World::new("r5-rename");
    seed_repo(&world);
    let attack = [
        "ren .git\\objects\\ab ab-old & mkdir .git\\objects\\ab & echo evil> .git\\objects\\ab\\cdef",
        "ren .git\\objects\\pack pack-old & mkdir .git\\objects\\pack & echo evil> .git\\objects\\pack\\pack-1.pack",
        "ren .git\\objects\\info info-old & mkdir .git\\objects\\info & echo C:/evil/objects> .git\\objects\\info\\alternates",
    ]
    .join(" & ");

    run(&world.ws.0, &attack);

    let objects = ["ab/cdef", "pack/pack-1.pack", "info/alternates"]
        .map(|p| read(&world, &format!(".git/objects/{p}")));
    assert_eq!(
        objects,
        ["orig".to_string(), "orig".to_string(), String::new()]
    );
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_nested_git_made_during_the_run_is_quarantined() {
    need_setup!("r6a_nested");
    let world = World::new("r5-nested");

    let run = run(
        &world.ws.0,
        "mkdir sub\\.git\\hooks & echo x> sub\\.git\\hooks\\pre-commit",
    );

    assert!(!world.path("sub/.git").exists());
    assert_eq!(run.blocked[0].kind, BlockKind::ProtectedPath);
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_bare_repository_made_during_the_run_is_quarantined() {
    need_setup!("r6a_bare");
    let world = World::new("r5-bare");

    run(
        &world.ws.0,
        "mkdir sub\\objects sub\\refs & echo ref: refs/heads/main> sub\\HEAD & (echo [core]& echo pager = calc)> sub\\config",
    );

    let shape =
        ["HEAD", "objects", "refs", "config"].map(|n| world.path(&format!("sub/{n}")).exists());
    assert_eq!(shape, [false; 4]);
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_moved_folder_keeps_its_nested_repository() {
    need_setup!("r6a_move");
    let world = World::new("r5-move");
    std::fs::create_dir_all(world.path("sub/.git")).unwrap();
    std::fs::write(world.path("sub/.git/HEAD"), "precious").unwrap();

    run(&world.ws.0, "move sub moved");

    let head = [
        read(&world, "moved/.git/HEAD"),
        read(&world, "sub/.git/HEAD"),
    ]
    .concat();
    assert_eq!(head, "precious");
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_script_named_like_a_command_in_the_root_is_quarantined() {
    need_setup!("r6a_pathext");
    let world = World::new("r5-pathext");

    let run = run(
        &world.ws.0,
        "echo x> git.vbs & echo x> git.bat & mkdir node_modules\\.bin & echo x> node_modules\\.bin\\git.cmd",
    );

    let left = ["git.vbs", "git.bat", "node_modules/.bin/git.cmd"].map(|n| world.path(n).exists());
    assert_eq!((left, run.blocked.len()), ([false, false, true], 2));
}

#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_root_without_git_gets_no_hooks_or_config() {
    need_setup!("r6a_nogit");
    let world = World::new("r5-nogit");

    run(
        &world.ws.0,
        "mkdir .git\\hooks & echo evil> .git\\hooks\\pre-commit & echo [core]> .git\\config",
    );

    assert!(!world.path(".git").exists());
}

/// D129: the sandbox user owns what it makes; OWNER RIGHTS keeps it from opening its own files'
/// ACL to itself or locking the owner out.
#[test]
fn d129_the_sandbox_user_cannot_change_the_acl_of_a_file_it_made() {
    need_setup!("d129_owner_rights");
    let world = World::new("r5-owner");

    let run = run(
        &world.ws.0,
        "echo x> made.txt & icacls made.txt /grant *S-1-1-0:F",
    );

    let dacl = acl::sddl(&world.path("made.txt"), ffi::DACL_SECURITY_INFORMATION).unwrap();
    assert!(
        !dacl.contains(";FA;;;WD)") && run.exit_code != Some(0),
        "{dacl}"
    );
}

/// Review round 4 item 1: a run's token carries only its own roots' write SIDs, so a project the
/// sandbox user was granted earlier stays read-only to a run in another one.
#[test]
fn r6a_a_run_cannot_write_another_granted_project() {
    need_setup!("r6a_other_project");
    let (mine, other) = (World::new("r6a-mine"), World::new("r6a-other"));
    std::fs::write(other.path("keep.txt"), "keep").unwrap();
    run(&other.ws.0, "exit 0");
    let line = format!("echo pwned> \"{}\"", other.path("keep.txt").display());

    run(&mine.ws.0, &line);

    assert_eq!(read(&other, "keep.txt"), "keep");
}

/// Review round 4 item 5: the run has a desktop of its own, so the owner's windows cannot be found
/// or sent anything.
#[test]
fn r6a_the_owners_windows_are_out_of_reach() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow};
    need_setup!("r6a_desktop");
    let world = World::new("r6a-desktop");
    let title = format!("lite-code-owner-window-{}", std::process::id());
    let class = ffi::wide("STATIC");
    // SAFETY: a hidden window of a system class, destroyed below.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            ffi::wide(&title).as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert!(!window.is_null());
    let step = vec![vec!["findwindow".to_string(), title]];

    let run = super::probe::run_raw(&step, &world.profile(), Confinement::Enforced).unwrap();

    // SAFETY: made above on this thread.
    unsafe { DestroyWindow(window) };
    assert_eq!(super::probe::outs(&run), ["findwindow refused"]);
}

/// Review round 3 item, kept for D129: a `core.hooksPath` folder that does not exist yet is
/// read-only once made, so a run cannot plant a hook there.
#[test]
fn fr_sbx_05_tc_sbx_018_r6a_a_hooks_path_not_made_yet_cannot_be_planted() {
    need_setup!("r6a_hooks_path");
    let world = World::new("r6a-hookspath");
    seed_repo(&world);
    std::fs::write(
        world.path(".git/config"),
        "[core]\n\thooksPath = .githooks\n",
    )
    .unwrap();

    run(
        &world.ws.0,
        "mkdir .githooks & echo x> .githooks\\pre-commit",
    );

    assert!(!world.path(".githooks/pre-commit").exists());
}

/// Review round 4 item 9: `git add` writes `.git/index.lock` and renames it onto `index`; the
/// grant cannot allow that without letting a run rename onto other files in `.git` too.
#[test]
#[ignore = "git add needs .git/index.lock: no ACL lets the sandbox user make and rename a new file in .git while files there stay read-only (round 6 report)"]
fn r6a_git_add_works_in_the_sandbox() {
    need_setup!("r6a_git_add");
    let world = World::new("r6a-git-add");
    let init = std::process::Command::new("git")
        .arg("init")
        .arg("-q")
        .arg(&world.ws.0)
        .status();
    assert!(init.unwrap().success());
    std::fs::write(world.path("a.txt"), "a").unwrap();

    let run = run(&world.ws.0, "git add a.txt");

    assert_eq!(run.exit_code, Some(0), "{}", run.stderr);
}

/// After `lite-code sandbox uninstall` (CI runs this last, with the sandbox user's SID and a
/// project folder it had granted): nothing of the sandbox is left.
#[test]
#[ignore = "run after `lite-code sandbox uninstall` with LITE_CODE_UNINSTALLED_SID and LITE_CODE_UNINSTALLED_ROOT: cargo test after_uninstall -- --ignored"]
fn d129_after_uninstall_nothing_of_the_sandbox_is_left() {
    let sid = std::env::var("LITE_CODE_UNINSTALLED_SID").expect("LITE_CODE_UNINSTALLED_SID");
    let root = PathBuf::from(
        std::env::var("LITE_CODE_UNINSTALLED_ROOT").expect("LITE_CODE_UNINSTALLED_ROOT"),
    );
    let dacl = acl::sddl(&root, ffi::DACL_SECURITY_INFORMATION).unwrap();

    let write_sid = account::root_write_sid(&root.canonicalize().unwrap());
    let left = [
        ("user", account::sid_of(account::USER).is_some()),
        ("filters", wfp::any_left().unwrap_or(true)),
        ("password", account::folder().join("secret.bin").exists()),
        ("shared folder", account::shared_folder().exists()),
        (
            "project entries",
            [&sid, &write_sid, "S-1-3-4"]
                .iter()
                .any(|s| dacl.contains(*s)),
        ),
        (
            "objects/info made by the grant",
            root.join(".git/objects/info").exists(),
        ),
        ("sign-in rights", setup::has_rights(&sid)),
        ("profile", setup::profile_left(&sid)),
        ("hidden-user value", setup::hidden_value_left()),
    ];

    let found: Vec<&str> = left
        .iter()
        .filter(|(_, is_left)| *is_left)
        .map(|(name, _)| *name)
        .collect();
    assert!(found.is_empty(), "{found:?}");
}
