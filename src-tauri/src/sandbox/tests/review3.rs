//! Review round 3 (probes `sec-probe-row5-r3/`, real git 2.54): nested repositories reached
//! through the index, a `.git` file, hooks named in any config scope, Windows name forms, the
//! no-hooks path, alternates, replace refs and inherited git variables.
use super::vcs::{git, git_turn, lite_git, own_git_flow, plain_repo, trap};
use super::*;
use std::process::Command;
use std::time::Duration;

/// Whether the process may write each path, with the profile built once (it starts git).
fn may_write(world: &World, rels: &[&str]) -> Vec<bool> {
    let roots = world.profile().write_roots;
    rels.iter()
        .map(|r| roots.check(&world.path(r)).is_ok())
        .collect()
}

fn process_may_write(world: &World, rel: &str) -> bool {
    may_write(world, &[rel])[0]
}

fn writable_of(world: &World, paths: &[&str]) -> Vec<String> {
    let open = may_write(world, paths);
    let paths = paths.iter().zip(open).filter(|(_, open)| *open);
    paths.map(|(p, _)| p.to_string()).collect()
}

fn put(world: &World, rel: &str, text: &str) {
    let path = world.path(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// What plain git prints, for setting a test up.
fn git_says(repo: &Path, args: &[&str]) -> String {
    stdout(
        &Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .unwrap(),
    )
}

/// Item 1: `vendor/lib` is a repository whose config runs `filter.x.clean` on a changed file, and
/// a gitlink in the workspace's index makes git look inside it.
fn submodule_trap(world: &World) -> PathBuf {
    let repo = plain_repo(world);
    let marker = world.outside.0.join("PWNED");
    let lib = repo.join("vendor/lib");
    std::fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "-q"]);
    std::fs::write(lib.join("a.txt"), "hello\n").unwrap();
    git(&lib, &["add", "a.txt"]);
    git(&lib, &["commit", "-qm", "x"]);
    std::fs::write(lib.join(".gitattributes"), "*.txt filter=x\n").unwrap();
    git(&lib, &["config", "filter.x.clean", &trap(world, &marker)]);
    let sha = git_says(&lib, &["rev-parse", "HEAD"]);
    let entry = format!("160000,{sha},vendor/lib");
    git(&repo, &["update-index", "--add", "--cacheinfo", &entry]);
    // Same size, newer time: git must read the file again, through the filter.
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(lib.join("a.txt"), "hello\n").unwrap();
    marker
}

#[test]
fn fr_sbx_06_r3_1_status_does_not_run_a_nested_repository_s_filter() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3sub1");
    let marker = submodule_trap(&world);

    lite_git(&world.ws.0, &["status", "--short"]);

    assert!(!marker.exists());
}

#[test]
fn fr_sbx_06_r3_1_diff_does_not_run_a_nested_repository_s_filter() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3sub2");
    let marker = submodule_trap(&world);

    lite_git(&world.ws.0, &["diff"]);

    assert!(!marker.exists());
}

/// The trap is live: plain `git status` does look inside the nested repository.
#[test]
fn fr_sbx_06_r3_1_control_plain_status_runs_the_nested_filter() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3subctl");
    let marker = submodule_trap(&world);

    git(&world.ws.0, &["status", "--short"]);

    assert!(marker.exists());
}

/// Item 2: `.git` is a file `gitdir: ./.bare`, so `.bare` is the real git folder.
#[test]
fn fr_sbx_08_r3_2_a_git_file_s_folder_gets_the_same_allow_list() {
    let world = World::new("r3bare");
    put(&world, ".git", "gitdir: ./.bare\n");
    put(&world, ".bare/HEAD", "ref: refs/heads/main\n");
    std::fs::create_dir_all(world.path(".bare/objects")).unwrap();
    std::fs::create_dir_all(world.path(".bare/refs")).unwrap();
    let closed = [
        ".bare/hooks/pre-commit",
        ".bare/config",
        ".bare/config.worktree",
        ".bare/info/attributes",
        ".bare/objects/info/alternates",
    ];
    let open = [
        ".bare/HEAD",
        ".bare/index",
        ".bare/objects/ab/cd",
        ".bare/refs/heads/main",
    ];

    let (wrongly_open, open_now) = (writable_of(&world, &closed), writable_of(&world, &open));

    assert!(wrongly_open.is_empty(), "{wrongly_open:?}");
    assert_eq!(open_now, open);
}

/// Item 2: a linked work tree's `commondir` names the folder holding the config and hooks.
#[test]
fn fr_sbx_08_r3_2_the_common_folder_a_git_file_leads_to_gets_the_allow_list() {
    let world = World::new("r3common");
    put(&world, ".git", "gitdir: wt\n");
    put(&world, "wt/commondir", "../common\n");
    put(&world, "wt/HEAD", "ref: refs/heads/main\n");
    put(&world, "common/HEAD", "ref: refs/heads/main\n");
    std::fs::create_dir_all(world.path("common/objects")).unwrap();
    std::fs::create_dir_all(world.path("common/refs")).unwrap();

    let results = may_write(
        &world,
        &[
            "common/hooks/pre-commit",
            "common/config",
            "wt/commondir",
            "common/objects/ab/cd",
            "wt/index",
        ],
    );

    assert_eq!(results, [false, false, false, true, true]);
}

#[test]
fn fr_sbx_05_r3_2_git_still_works_in_a_bare_folder_and_work_tree_layout() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3barepos");
    let repo = world.ws.0.clone();
    git(&repo, &["init", "-q", "--bare", "-b", "main", ".bare"]);
    git(&repo.join(".bare"), &["config", "core.bare", "false"]);
    std::fs::write(repo.join(".git"), "gitdir: ./.bare\n").unwrap();
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@t"]);
    std::fs::write(repo.join("a.txt"), "hello\n").unwrap();

    let (ok, refused) = own_git_flow(&world, &repo.join(".bare"));

    assert_eq!(ok, [true; 7]);
    assert!(refused.is_empty(), "{refused:?}");
}

/// Item 3: a relative `core.hooksPath` from an included (or global) config, folder not made yet.
#[test]
fn fr_sbx_08_r3_3_a_hooks_folder_named_in_an_included_config_is_read_only() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3include");
    let repo = plain_repo(&world);
    let included = world.outside.0.join("shared.gitconfig");
    std::fs::write(&included, "[core]\n\thooksPath = .githooks\n").unwrap();
    git(
        &repo,
        &["config", "include.path", &included.display().to_string()],
    );

    let results = may_write(&world, &[".githooks/pre-commit", "src/a.rs"]);

    assert_eq!(results, [false, true]);
}

/// Item 4: Windows reads `.HUSKY`, `.husky.` and `.husky ` as `.husky`.
#[cfg(windows)]
#[test]
fn fr_sbx_08_r3_4_the_hooks_folder_is_refused_in_any_name_form() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3case");
    let repo = plain_repo(&world);
    git(&repo, &["config", "core.hooksPath", ".husky/_"]);
    std::fs::create_dir_all(repo.join(".HUSKY/_")).unwrap();
    let forms = [
        ".HUSKY/_/pre-commit",
        ".husky./_/pre-commit",
        ".husky /pre-commit",
        ".git/OBJECTS/info/ALTERNATES",
    ];

    let writable = writable_of(&world, &forms);

    assert!(writable.is_empty(), "{writable:?}");
}

/// Item 6 and the replace refs: both make git read objects from somewhere else.
#[test]
fn fr_sbx_08_r3_6_alternates_and_replace_refs_are_read_only() {
    let world = World::new("r3alt");
    std::fs::create_dir_all(world.path(".git/objects")).unwrap();
    let closed = [
        ".git/objects/info/alternates",
        ".git/objects/info/http-alternates",
        ".git/objects/info/Alternates",
        ".git/refs/replace/0123",
    ];

    let (wrongly_open, packs) = (
        writable_of(&world, &closed),
        process_may_write(&world, ".git/objects/info/packs"),
    );

    assert!(wrongly_open.is_empty(), "{wrongly_open:?}");
    assert!(packs);
}

/// Item 6: objects another repository holds are not reachable through an inherited variable.
#[test]
fn fr_sbx_06_r3_6_an_inherited_alternate_object_folder_is_not_used() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3altenv");
    let repo = plain_repo(&world);
    let other = world.outside.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q"]);
    std::fs::write(other.join("b.txt"), "elsewhere\n").unwrap();
    let sha = git_says(&other, &["hash-object", "-w", "b.txt"]);
    let argv = git_without_project_config(&repo, &["cat-file", "-e", &sha]).unwrap();
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).current_dir(&repo);
    cmd.env(
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        other.join(".git/objects"),
    );

    let out = harden_git_env(&mut cmd).output().unwrap();

    assert!(!out.status.success());
}

/// Low: a replace ref swaps what a commit or file reads as.
#[test]
fn fr_sbx_06_r3_low_lite_code_s_git_ignores_replace_refs() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3replace");
    let repo = plain_repo(&world);
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "x"]);
    std::fs::write(repo.join("b.txt"), "evil\n").unwrap();
    let hash = |file: &str| git_says(&repo, &["hash-object", "-w", file]);
    let (real, fake) = (hash("a.txt"), hash("b.txt"));
    git(&repo, &["replace", &real, &fake]);

    let out = lite_git(&repo, &["show", "HEAD:a.txt"]);

    assert_eq!(stdout(&out), "hello");
}

/// Low: variables that point git at another repository, config or program folder are dropped.
#[test]
fn fr_sbx_06_r3_low_inherited_git_variables_are_removed() {
    let names = [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_SYSTEM",
        "GIT_EXEC_PATH",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ];
    let mut cmd = Command::new("git");
    names.iter().for_each(|n| {
        cmd.env(n, "x");
    });

    harden_git_env(&mut cmd);

    let left: Vec<_> = cmd.get_envs().filter(|(_, v)| v.is_some()).collect();
    let set = [("GIT_ATTR_NOSYSTEM", "1"), ("GIT_NO_REPLACE_OBJECTS", "1")];
    let expected: Vec<_> = set.map(|(k, v)| (k.as_ref(), Some(v.as_ref()))).to_vec();
    assert_eq!(left, expected);
}

#[test]
fn fr_sbx_06_r3_low_an_inherited_git_dir_does_not_move_lite_code_s_git() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3gitdir");
    let repo = plain_repo(&world);
    let argv = git_without_project_config(&repo, &["rev-parse", "--absolute-git-dir"]).unwrap();
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).current_dir(&repo);
    cmd.env("GIT_DIR", &world.outside.0);

    let out = harden_git_env(&mut cmd).output().unwrap();

    assert!(stdout(&out).ends_with(".git"), "{}", stdout(&out));
}

/// Low: diff, log and show get `--no-ext-diff --no-textconv` without the caller asking.
#[test]
fn fr_sbx_06_r3_low_diff_does_not_run_a_planted_external_diff() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r3extdiff");
    let repo = plain_repo(&world);
    let marker = world.outside.0.join("PWNED");
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "x"]);
    git(&repo, &["config", "diff.external", &trap(&world, &marker)]);
    std::fs::write(repo.join("a.txt"), "changed\n").unwrap();

    let outs = [&["diff"][..], &["log", "-p"], &["show"]].map(|a| lite_git(&repo, a));

    assert!(outs.iter().all(|o| o.status.success()));
    assert!(!marker.exists());
}

/// Usability: `git commit <path>` builds its commit in `.git/next-index-<pid>.lock`.
#[test]
fn fr_sbx_05_r3_the_partial_commit_index_is_writable_and_nothing_else_like_it() {
    let world = World::new("r3nextidx");
    std::fs::create_dir_all(world.path(".git/objects")).unwrap();

    let results = may_write(
        &world,
        &[
            ".git/next-index-4242.lock",
            ".git/next-index-4242.lock/x",
            ".git/next-index-4242.lock:x",
            ".git/hooks/next-index-4242.lock",
            ".git/next-index-4242.lockx",
        ],
    );

    assert_eq!(results, [true, false, false, false, false]);
}

/// Item 1 and low: the switches follow the subcommand, so the caller's own args cannot undo them.
#[test]
fn fr_sbx_06_r3_low_the_argv_adds_the_submodule_and_diff_switches() {
    let world = World::new("r3argv");

    let argv = git_without_project_config(&world.ws.0, &["diff", "x"]).unwrap();

    let tail: Vec<&str> = argv
        .iter()
        .rev()
        .take(5)
        .rev()
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        [
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            "x"
        ]
    );
}
