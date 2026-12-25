//! Checks that need no sandbox setup: refusals before a run, the after-run scan, ACL edits and the
//! journal.
use super::*;

#[test]
fn d105_the_home_folder_and_its_parents_are_refused_as_a_write_root() {
    let home = home().unwrap();

    let refused = [home.clone(), home.parent().unwrap().to_path_buf()]
        .iter()
        .all(|root| too_broad(root, &home));

    assert!(refused);
}

#[test]
fn d105_a_drive_root_is_refused_as_a_write_root() {
    let home = home().unwrap();

    assert!(too_broad(Path::new(r"\\?\D:\"), &home));
}

#[test]
fn d105_appdata_and_folders_in_it_are_refused_as_a_write_root() {
    let home = home().unwrap();

    let refused = [
        home.join("AppData"),
        home.join("AppData").join("Roaming").join("npm"),
    ]
    .iter()
    .all(|root| too_broad(root, &home));

    assert!(refused);
}

#[test]
fn d105_the_temp_folder_is_refused_but_a_folder_in_it_is_accepted() {
    let home = home().unwrap();
    let temp = std::env::temp_dir().canonicalize().unwrap();

    let refused = (
        too_broad(&temp, &home),
        too_broad(&temp.join("project"), &home),
    );

    assert_eq!(refused, (temp.starts_with(home.join("AppData")), false));
}

#[test]
fn d105_a_project_folder_inside_home_is_accepted() {
    let home = home().unwrap();

    assert!(!too_broad(&home.join("projects").join("app"), &home));
}

#[test]
fn d129_without_setup_the_status_says_what_to_run() {
    let status = WindowsBackend.status();

    let fits = match (account::readiness(), &status) {
        (account::Readiness::Ready(_), SandboxStatus::Available) => true,
        (account::Readiness::NotSetUp, SandboxStatus::Unavailable { remedy, .. }) => {
            remedy.contains("lite-code sandbox setup")
        }
        (account::Readiness::FiltersGone, SandboxStatus::Unavailable { remedy, .. }) => {
            remedy.contains("lite-code sandbox setup")
        }
        (account::Readiness::SecondaryLogonOff, SandboxStatus::Unavailable { remedy, .. }) => {
            remedy.contains("seclogon")
        }
        _ => false,
    };
    assert!(fits, "{status:?}");
}

#[test]
fn d129_only_sandbox_command_lines_are_taken_by_the_cli() {
    let args = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();

    let taken = (
        cli(&args(&["lite-code"])),
        cli(&args(&["lite-code", "sandbox", "nonsense"])),
    );

    assert_eq!(taken, (None, Some(2)));
}

#[test]
fn d129_a_runner_spec_survives_the_trip_to_the_runner() {
    let spec = runner::Spec {
        argv: vec!["cmd".into(), "/C".into(), "echo \"a b\" & exit 3".into()],
        cwd: PathBuf::from(r"C:\some folder"),
        roots: vec![PathBuf::from(r"C:\some folder")],
    };

    let text = runner::encode(&spec).unwrap();

    let back: runner::Spec = serde_json::from_str(&text).unwrap();
    assert_eq!(back.argv, spec.argv);
}

/// Review round 4 item 5: deeper than the walk goes is refused before anything runs.
#[test]
fn fr_sbx_05_r6a_a_folder_nested_too_deep_is_refused_without_a_crash() {
    let world = World::new("r5-deep");
    let deep = (0..600).fold(world.ws.0.clone(), |p, _| p.join("a"));
    std::fs::create_dir_all(&deep).unwrap();
    let rules = world.profile().write_roots.rules();

    let found = scan::suspects(&rules).unwrap();

    let refused = refuse_too_deep(&found).err().map(|e| e.kind());
    assert_eq!(refused, Some(io::ErrorKind::InvalidInput));
}

/// Review round 4 item 3: what cannot be moved aside stays where it is and is reported.
#[test]
fn fr_sbx_05_tc_sbx_018_r6a_what_cannot_be_quarantined_stays_and_is_reported() {
    let world = World::new("r5-stuck");
    let rules = world.profile().write_roots.rules();
    let before = scan::suspects(&rules).unwrap();
    std::fs::create_dir_all(world.path("sub/.git")).unwrap();
    std::fs::write(world.path("sub/.git/a-commit"), "work").unwrap();
    let _held = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .share_mode(0)
        .open(world.path("sub/.git/z-held"))
        .unwrap();

    let blocked = scan::quarantine_new(&rules, &before);

    let kept = std::fs::read_to_string(world.path("sub/.git/a-commit")).unwrap_or_default();
    assert_eq!(
        (kept.as_str(), blocked.map(|b| b.len()).ok()),
        ("work", Some(1))
    );
}

/// Review round 3: a script named like a command counts only directly in the root, where cmd
/// looks first; `node_modules\.bin\git.cmd` is left alone.
#[test]
fn fr_sbx_05_tc_sbx_018_r6a_only_a_script_in_the_root_shadows_a_command() {
    let world = World::new("r5-shadow");
    let rules = world.profile().write_roots.rules();
    let before = scan::suspects(&rules).unwrap();
    std::fs::create_dir_all(world.path("node_modules/.bin")).unwrap();
    for name in ["git.vbs", "git.js", "node_modules/.bin/git.cmd"] {
        std::fs::write(world.path(name), "x").unwrap();
    }

    let blocked = scan::quarantine_new(&rules, &before).unwrap();

    let left = ["git.vbs", "git.js", "node_modules/.bin/git.cmd"].map(|n| world.path(n).exists());
    assert_eq!((left, blocked.len()), ([false, false, true], 2));
}

/// Review round 4 item 6: two changes to the same ACL at once must not lose each other's entry.
#[test]
fn fr_sbx_01_r6a_acl_changes_made_at_once_are_not_lost() {
    let world = World::new("r5-acl-race");
    let file = world.path("shared.txt");
    std::fs::write(&file, "x").unwrap();

    let lost: usize = (0..8)
        .map(|i| {
            let file = file.clone();
            std::thread::spawn(move || {
                let sid = format!("S-1-5-21-1-2-3-{}", 1000 + i);
                let lost_one = || {
                    let entry = [(sid.as_str(), ffi::GRANT_ACCESS, acl::READ_EXECUTE)];
                    acl::add(&file, &entry, acl::Reach::Tree).unwrap();
                    let kept = acl::sddl(&file, ffi::DACL_SECURITY_INFORMATION).unwrap();
                    acl::revoke(&file, &[&sid]).unwrap();
                    !kept.contains(&sid)
                };
                (0..20).filter(|_| lost_one()).count()
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|t| t.join().unwrap())
        .sum();

    assert_eq!(lost, 0);
}

/// Review round 3: a run of rounds 2–4 that died left a Low label and recorded a Low label as the
/// one to put back; the next start takes it off all the same.
#[test]
fn fr_sbx_01_r6a_a_low_label_left_by_a_dead_run_is_taken_off_at_start() {
    let _one_at_a_time = os_backend_lock();
    let world = World::new("r5-low");
    let root = world.ws.0.canonicalize().unwrap();
    let logon = token::logon_sid_text().unwrap();
    let owner = [(logon.as_str(), ffi::GRANT_ACCESS, acl::WRITE_OWNER)];
    acl::add(&root, &owner, acl::Reach::Tree).unwrap();
    let low = acl::LOW_LABEL;
    acl::set_label(&root, low).unwrap();
    let left = journal::Change {
        sids: vec![logon.clone()],
        label: Some(low.to_string()),
        ..journal::Change::at(&root, acl::Reach::Tree)
    };
    let file = journal::folder_for_tests().join(format!("{}-r5-low.jsonl", dead_pid()));
    journal::record_to(&file, &left).unwrap();

    journal::recover();

    let label = acl::own_label(&root).unwrap();
    assert!(!label.contains("LW") && !file.exists(), "{label}");
}

/// A pid no process has now: one that just ended.
fn dead_pid() -> u32 {
    let mut child = std::process::Command::new("cmd")
        .args(["/C", "exit"])
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

/// Review round 4 item 1: each project has its own write SID, the same every time.
#[test]
fn r6a_each_project_folder_has_its_own_stable_write_sid() {
    let sid = |p: &str| account::root_write_sid(Path::new(p));

    let sids = (sid(r"C:\work\a"), sid(r"C:\work\b"), sid(r"C:\WORK\A"));

    assert!(sids.0 != sids.1 && sids.0 == sids.2 && sids.0.starts_with("S-1-5-21-"));
}

/// Review round 4 item 2: a network path is refused before the run; URLs and local device paths
/// are not network paths.
#[test]
fn r6a_a_network_path_in_a_command_is_refused() {
    let spec = |line: &str| runner::Spec {
        argv: vec!["cmd".into(), "/C".into(), line.into()],
        cwd: PathBuf::from(r"C:\work"),
        roots: Vec::new(),
    };
    let refused = |line: &str| runner::refuse_network_paths(&spec(line)).is_err();

    let results = [
        refused(r"type \\evil\share\x"),
        refused("type //evil/share/x"),
        refused(r"dir \\?\UNC\evil\share"),
        refused("git clone https://example.com/x"),
        refused(r"type \\?\C:\work\x"),
        refused(r"echo x> \\.\pipe\p"),
    ];

    assert_eq!(results, [true, true, true, false, false, false]);
}

/// Found by the first run after a real setup (2026-12-24): source code and JSON double every
/// separator, and those local paths were refused as network ones.
#[test]
fn r6a_a_local_path_with_doubled_separators_is_not_a_network_path() {
    let refused = |word: &str| {
        let spec = runner::Spec {
            argv: vec!["node".into(), word.into()],
            cwd: PathBuf::from(r"C:\work"),
            roots: Vec::new(),
        };
        runner::refuse_network_paths(&spec).is_err()
    };
    let local = [
        r#"[["write","C:\\work\\x"]]"#,
        r"C:\\\\work\\\\x",
        r"src\\lib\\x",
        r"C:\\Program Files (x86)\\x",
        "https://example.com//x",
        "print(7 // 2)",
        "f() // note",
        r#"grep "\\." a"#,
        r#"s.replace("\\", "/")"#,
        r"${ROOT}\\src",
        r"type \??\C:\work\x",
        r"dir logs\??\*.log",
        "ls src/??/x.js",
    ];
    let network = [
        r#"["\\\\evil\\share"]"#,
        r"/G:\\evil\share",
        r"-I\\evil\share",
        r"--out=\\evil\share",
        "file://evil/share",
        r"\\\\?\\UNC\\evil\\share",
        r"type \\?\GLOBALROOT\Device\Mup\evil\share",
        r"dir \\?\Global\UNC\evil\share",
        r"type \\.\C:\..\UNC\evil\share",
        r"type \??\UNC\evil\share",
        r"dir\\evil\share",
        r"cd FileSystem::\\evil\share",
        r"type \\%HOST%\share",
        r#"type \\"evil"\share"#,
        r#"type "\\"evil\share"#,
        r"dir/b/s\\evil\share",
    ];

    assert_eq!(local.map(refused), [false; 13]);
    assert_eq!(network.map(refused), [true; 16]);
}

#[test]
fn r6a_a_network_folder_as_the_working_folder_is_refused() {
    let spec = runner::Spec {
        argv: vec!["cmd".into()],
        cwd: PathBuf::from(r"\\evil\share"),
        roots: Vec::new(),
    };

    assert!(runner::refuse_network_paths(&spec).is_err());
}

/// Review round 4 item 6: a variable name with `=` or a NUL, or a value with a NUL, would set or
/// hide another variable in the block.
#[test]
fn r6a_an_environment_that_could_smuggle_a_variable_is_refused() {
    let env = |k: &str, v: &str| std::collections::BTreeMap::from([(k.to_string(), v.to_string())]);
    let refused = |k: &str, v: &str| launch::check_env(&env(k, v)).is_err();

    let results = [
        refused("A=B", "x"),
        refused("A\0B", "x"),
        refused("A", "x\0PATH=evil"),
        refused("", "x"),
        refused("NODE_OPTIONS", "--max-old-space-size=4096"),
    ];

    assert_eq!(results, [true, true, true, true, false]);
}

/// Review round 4 item 4: the grant record lives where the sandbox user cannot write.
#[test]
fn r6a_project_grants_are_recorded_in_program_data() {
    let file = project::granted_file();

    let program_data = std::env::var_os("ProgramData").map(PathBuf::from).unwrap();
    assert!(file.starts_with(program_data));
}

/// Found by the first run after a real setup (2026-12-24): Windows refused the write SIDs in a
/// restricted token, so no command could start.
#[test]
fn r6a_windows_makes_a_token_restricted_to_the_write_sids() {
    let sids = [
        account::profile_write_sid(),
        account::root_write_sid(Path::new(r"C:\work\a")),
    ];

    let token = token::write_restricted(&sids);

    assert!(token.is_ok(), "{:?}", token.err());
}

/// Round 2 of the security gate: texts with `\\` that are not paths, and the paths that still are.
#[test]
fn r6a_a_regex_or_comment_is_not_a_network_path_and_a_share_still_is() {
    let refused = |argv: &[&str]| {
        let spec = runner::Spec {
            argv: argv.iter().map(|a| a.to_string()).collect(),
            cwd: PathBuf::from(r"C:\work"),
            roots: Vec::new(),
        };
        runner::refuse_network_paths(&spec).is_err()
    };
    let code = |text: &str| refused(&["C:\\py\\python.exe", "-I", "-c", text]);
    let script = |text: &str| refused(&["node.exe", "-e", text]);
    let shell = |text: &str| refused(&["cmd", "/C", text]);
    let fine_code = [
        r"re.match('\\d', '1')",
        "7 //2",
        r"re.match('\\w\\d', 'a1')",
        r"re.findall('\\d+\\s*', s)",
        "//comment",
    ];
    let fine_shell = [r#"findstr "\\d+" a.txt"#, r#"findstr "\\w*x" a.txt"#];
    let bad_code = [
        r#"open("\\\\host\\share\\x")"#,
        r#"open(r"\\host\share\x")"#,
        r"open(r'\\host\\share')",
        r#"open("//host/share/x")"#,
        r#"open(r"\\?\UNC\host\share")"#,
        r#"open(r"\\d\share")"#,
        r#"open("\\\\d\\share")"#,
    ];
    let bad_shell = [
        r"net view \\host",
        r"dir \\host\share",
        r"dir \\d",
        r"copy \\host\s\f+b c",
        r"dir\\host\share",
    ];

    assert_eq!(fine_code.map(code), [false; 5]);
    assert_eq!(fine_code.map(script), [false; 5]);
    assert_eq!(fine_shell.map(shell), [false; 2]);
    assert_eq!(bad_code.map(code), [true; 7]);
    assert_eq!(bad_code.map(script), [true; 7]);
    assert_eq!(bad_shell.map(shell), [true; 5]);
}
