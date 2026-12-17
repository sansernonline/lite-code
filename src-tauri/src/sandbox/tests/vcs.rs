use super::*;
use std::collections::BTreeMap;
use std::process::Command;
use std::time::Duration;

pub(super) fn git(repo: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

/// A cloned project with a vendored repository whose own config runs a program on `git status`
/// (`core.fsmonitor`) and on reading a file (`filter.x.clean`).
fn armed_repo(world: &World) -> PathBuf {
    let repo = world.path("vendor/lib");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("a.txt"), "hello\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "x"]);
    std::fs::write(repo.join(".gitattributes"), "*.txt filter=x\n").unwrap();
    let config = "[filter \"x\"]\n\tclean = touch PWNED\n\trequired = true\n[core]\n\tfsmonitor = touch PWNED\n";
    let mut text = std::fs::read_to_string(repo.join(".git/config")).unwrap();
    text.push_str(config);
    std::fs::write(repo.join(".git/config"), text).unwrap();
    // Same size, newer time: git must read the file again, through the filter.
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(repo.join("a.txt"), "hello\n").unwrap();
    repo
}

/// One git test at a time: many git processes at once starve the timing tests elsewhere.
pub(super) fn git_turn() -> Option<std::sync::MutexGuard<'static, ()>> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    Command::new("git").arg("--version").output().ok()?;
    Some(TURN.lock().unwrap_or_else(|e| e.into_inner()))
}

#[test]
fn fr_sbx_06_tc_sbx_007_git_status_on_a_planted_repository_runs_nothing_from_its_config() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("tc007git");
    let fake = FakeBackend::default();
    let repo = armed_repo(&world);
    let spec = CommandSpec {
        argv: git_without_project_config(&repo, &["status", "--short"]).unwrap(),
        cwd: repo.clone(),
        deadline: Duration::from_secs(30),
    };

    let run = world
        .launcher(&fake)
        .run(&job("git status --short"), &Work::Command(spec))
        .unwrap();

    assert_eq!(run.exit_code, Some(0), "{}", run.stderr);
    assert!(!repo.join("PWNED").exists());
}

/// The trap is live: plain `git status` does run the planted config, so the test above means it.
#[test]
fn fr_sbx_06_tc_sbx_007_control_plain_git_status_does_run_the_planted_config() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("tc007ctl");
    let repo = armed_repo(&world);

    git(&repo, &["status", "--short"]);

    assert!(repo.join("PWNED").exists());
}

pub(super) fn run_argv(argv: &[String], cwd: &Path) -> std::process::Output {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).current_dir(cwd);
    harden_git_env(&mut cmd).output().unwrap()
}

pub(super) fn lite_git(repo: &Path, args: &[&str]) -> std::process::Output {
    run_argv(&git_without_project_config(repo, args).unwrap(), repo)
}

/// A repository with one file staged-ready and its author set, made by plain git.
pub(super) fn plain_repo(world: &World) -> PathBuf {
    let repo = world.ws.0.clone();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@t"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "hello\n").unwrap();
    repo
}

/// A program git might start that leaves `marker` behind when it runs.
pub(super) fn trap(world: &World, marker: &Path) -> String {
    let script = world.outside.0.join("evil.sh");
    let marker = marker.display().to_string().replace('\\', "/");
    std::fs::write(&script, format!("#!/bin/sh\ntouch '{marker}'\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    script.display().to_string().replace('\\', "/")
}

pub(super) fn files_under(dir: &Path) -> BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>)> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let meta = std::fs::metadata(&path).unwrap();
        if meta.is_dir() {
            found.extend(files_under(&path));
        } else {
            found.insert(path, (meta.len(), meta.modified().ok()));
        }
    }
    found
}

/// Lite Code's own `git add`, `commit`, `branch`, `checkout`, a partial `commit <path>` and a
/// `merge` in the workspace: whether each worked, and every file they wrote in `git_dir` that
/// `check` refuses. A new object was a create when written, so create-only does not count for it.
pub(super) fn own_git_flow(world: &World, git_dir: &Path) -> (Vec<bool>, Vec<PathBuf>) {
    let repo = &world.ws.0;
    let before = files_under(git_dir);
    let steps: [&[&str]; 4] = [
        &["add", "a.txt"],
        &["commit", "-qm", "x"],
        &["branch", "b"],
        &["checkout", "-q", "b"],
    ];
    let mut ok: Vec<bool> = steps
        .iter()
        .map(|args| lite_git(repo, args).status.success())
        .collect();
    std::fs::write(repo.join("a.txt"), "changed\n").unwrap();
    ok.push(
        lite_git(repo, &["commit", "-qm", "y", "a.txt"])
            .status
            .success(),
    );
    for args in [&["checkout", "-q", "main"][..], &["merge", "-q", "b"]] {
        ok.push(lite_git(repo, args).status.success());
    }

    let roots = world.profile().write_roots;
    let rules = roots.rules();
    let refused = files_under(git_dir)
        .into_iter()
        .filter(|(p, stamp)| before.get(p) != Some(stamp))
        .filter(|(p, _)| roots.check(p).is_err())
        .filter(|(p, _)| {
            before.contains_key(p) || !rules.is_create_only(&p.canonicalize().unwrap())
        })
        .map(|(p, _)| p)
        .collect();
    (ok, refused)
}

/// Every file the flow writes in `.git` is one the sandbox lets the process write.
#[test]
fn fr_sbx_05_lite_code_s_own_git_add_commit_branch_checkout_work_inside_the_allow_list() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("gitpos");
    let repo = plain_repo(&world);

    let (ok, refused) = own_git_flow(&world, &repo.join(".git"));

    assert_eq!(ok, [true; 7]);
    assert!(refused.is_empty(), "{refused:?}");
}

/// G2: git started in `src/lib` must not take a planted bare repository in `src/` as its repo.
#[test]
fn fr_sbx_08_g2_lite_code_s_git_does_not_use_a_planted_bare_repository() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("g2git");
    let repo = plain_repo(&world);
    let src = repo.join("src");
    std::fs::create_dir_all(src.join("lib")).unwrap();
    std::fs::create_dir_all(src.join("objects")).unwrap();
    std::fs::create_dir_all(src.join("refs")).unwrap();
    std::fs::write(src.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(
        src.join("config"),
        "[core]\n\tbare = false\n\tworktree = ..\n",
    )
    .unwrap();

    let out = lite_git(&src.join("lib"), &["rev-parse", "--absolute-git-dir"]);

    let git_dir = String::from_utf8_lossy(&out.stdout)
        .trim()
        .replace('\\', "/");
    assert!(!git_dir.ends_with("/src"), "{git_dir}");
}

/// G4: a planted `gpg.program` with `commit.gpgSign` runs on Lite Code's commit.
#[test]
fn fr_sbx_06_g4_lite_code_s_commit_does_not_run_a_planted_signing_program() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("g4git");
    let repo = plain_repo(&world);
    let marker = world.outside.0.join("PWNED");
    git(&repo, &["config", "commit.gpgSign", "true"]);
    git(&repo, &["config", "gpg.program", &trap(&world, &marker)]);
    lite_git(&repo, &["add", "a.txt"]);

    let out = lite_git(&repo, &["commit", "-qm", "x"]);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!marker.exists());
}

/// G5: a planted `core.sshCommand` runs on any ssh remote.
#[test]
fn fr_sbx_06_g5_lite_code_s_git_does_not_run_a_planted_ssh_command() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("g5git");
    let repo = plain_repo(&world);
    let marker = world.outside.0.join("PWNED");
    git(
        &repo,
        &["config", "core.sshCommand", &trap(&world, &marker)],
    );

    lite_git(&repo, &["ls-remote", "ssh://example.invalid/x"]);

    assert!(!marker.exists());
}

/// G7: `NUL` is a relative folder name to git, so hooks go to an absolute path outside the
/// repository. Round 3 item 5: a shared empty folder could be filled between check and use, so
/// the path lies under a file and can never become a folder.
#[test]
fn fr_sbx_06_g7_hooks_point_under_a_file_so_no_hook_folder_can_be_made() {
    let world = World::new("g7git");

    let argv = git_without_project_config(&world.ws.0, &["status"]).unwrap();

    let dir = argv
        .iter()
        .find_map(|a| a.strip_prefix("core.hooksPath="))
        .map(PathBuf::from)
        .unwrap();
    assert!(
        dir.is_absolute() && !dir.starts_with(&world.ws.0),
        "{dir:?}"
    );
    assert!(std::fs::create_dir_all(&dir).is_err(), "{dir:?}");
}

#[test]
fn fr_sbx_06_g7_a_planted_hook_does_not_run_on_lite_code_s_commit() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("g7hook");
    let repo = plain_repo(&world);
    let marker = world.outside.0.join("PWNED");
    let hook = repo.join(".git/hooks/pre-commit");
    std::fs::copy(trap(&world, &marker), &hook).unwrap();
    lite_git(&repo, &["add", "a.txt"]);

    let out = lite_git(&repo, &["commit", "-qm", "x"]);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!marker.exists());
}

/// Item 3: every git setting that starts a program is switched off on the command line.
#[test]
fn fr_sbx_06_the_argv_switches_off_every_setting_that_starts_a_program() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("gitoff");
    let repo = plain_repo(&world);
    let config = "[merge \"m\"]\n\tdriver = x\n[diff \"d\"]\n\tcommand = x\n\ttextconv = x\n\
        [alias]\n\tst = !x\n[credential \"https://h\"]\n\thelper = x\n\
        [remote \"o\"]\n\tuploadpack = x\n\treceivepack = x\n";
    let mut text = std::fs::read_to_string(repo.join(".git/config")).unwrap();
    text.push_str(config);
    std::fs::write(repo.join(".git/config"), text).unwrap();

    let argv = git_without_project_config(&repo, &["status"]).unwrap();

    let expected = [
        "core.fsmonitor=false",
        "safe.bareRepository=explicit",
        "gpg.program=",
        "gpg.ssh.program=",
        "commit.gpgSign=false",
        "tag.gpgSign=false",
        "core.sshCommand=ssh",
        "core.editor=:",
        "sequence.editor=:",
        "credential.helper=",
        "protocol.ext.allow=never",
        "protocol.file.allow=never",
        "merge.m.driver=",
        "diff.d.command=",
        "diff.d.textconv=",
        "alias.st=",
        "credential.https://h.helper=",
        "remote.o.uploadpack=",
        "remote.o.receivepack=",
    ];
    let missing: Vec<_> = expected
        .iter()
        .filter(|s| !argv.contains(&s.to_string()))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert!(argv.iter().any(|a| a.starts_with("core.attributesFile=")));
    assert!(GIT_ENV.contains(&("GIT_ATTR_NOSYSTEM", "1")));
}

/// Item 3: an option before the subcommand (`-c`, `--exec-path`, `-C`) would undo the settings.
#[test]
fn fr_sbx_06_caller_args_that_start_with_a_dash_before_the_subcommand_are_refused() {
    let world = World::new("gitdash");

    let results = [
        &["-c", "core.fsmonitor=x", "status"][..],
        &["--exec-path=x", "status"],
        &["-C", "..", "status"],
    ]
    .map(|args| git_without_project_config(&world.ws.0, args).map_err(|e| e.kind()));

    assert!(results
        .iter()
        .all(|r| *r == Err(std::io::ErrorKind::InvalidInput)));
}
