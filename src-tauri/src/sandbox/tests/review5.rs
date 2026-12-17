//! Review round 5: `packed-refs`, hooks folders named only in an included config, and the
//! environment variables that name a program git starts.
use super::vcs::{git, git_turn, lite_git, own_git_flow, plain_repo, trap};
use super::*;
use std::process::Command;

fn may_write(world: &World, rels: &[&str]) -> Vec<bool> {
    let roots = world.profile().write_roots;
    rels.iter()
        .map(|r| roots.check(&world.path(r)).is_ok())
        .collect()
}

fn append(path: &Path, text: &str) {
    let mut all = std::fs::read_to_string(path).unwrap_or_default();
    all.push_str(text);
    std::fs::write(path, all).unwrap();
}

/// Item 1: a planted `<sha> refs/replace/<sha>` line makes the user's `git show` print other content.
#[test]
fn fr_sbx_08_r5_1_packed_refs_is_read_only() {
    let world = World::new("r5packed");
    std::fs::create_dir_all(world.path(".git/objects")).unwrap();

    let results = may_write(
        &world,
        &[
            ".git/packed-refs",
            ".git/packed-refs.lock",
            ".git/refs/heads/x",
        ],
    );

    assert_eq!(results, [false, false, true]);
}

/// Item 1: with `packed-refs.lock` impossible to create (a folder stands in for the refusal),
/// Lite Code's own add, commit, branch, checkout and `commit <path>` still work.
#[test]
fn fr_sbx_05_r5_1_own_git_flow_works_without_writing_packed_refs() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r5flow");
    let repo = plain_repo(&world);
    std::fs::create_dir_all(repo.join(".git/packed-refs.lock")).unwrap();

    let (ok, refused) = own_git_flow(&world, &repo.join(".git"));

    assert_eq!((ok, refused), (vec![true; 7], vec![]));
}

/// Item 1, the known cost: deleting a branch locks `packed-refs`, so it is refused in the sandbox.
#[test]
fn fr_sbx_05_r5_1_branch_delete_needs_packed_refs_and_is_refused() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r5branchd");
    let repo = plain_repo(&world);
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "x"]);
    git(&repo, &["branch", "b"]);
    std::fs::create_dir_all(repo.join(".git/packed-refs.lock")).unwrap();

    let out = lite_git(&repo, &["branch", "-d", "b"]);

    assert!(!out.status.success());
}

/// Item 2: a hooks folder named in a file included only on another branch, or in
/// `config.worktree`, is not in effect now but is after a checkout.
#[test]
fn fr_sbx_08_r5_2_hooks_folders_named_in_any_repository_config_file_are_read_only() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r5hooks");
    let repo = plain_repo(&world);
    append(
        &repo.join(".git/config"),
        "[includeIf \"onbranch:release\"]\n\tpath = ../inc.cfg\n",
    );
    std::fs::write(repo.join("inc.cfg"), "[core]\n\thooksPath = .next-hooks\n").unwrap();
    append(
        &repo.join(".git/config.worktree"),
        "[Core]\n\tHooksPath = \"tools/hooks\" ; note\n",
    );

    let results = may_write(
        &world,
        &[
            ".next-hooks/pre-commit",
            "tools/hooks/pre-commit",
            "src/a.rs",
        ],
    );

    assert_eq!(results, [false, false, true]);
}

const PROGRAM_VARIABLES: [&str; 11] = [
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "GIT_EDITOR",
    "GIT_SEQUENCE_EDITOR",
    "GIT_PROXY_COMMAND",
    "GIT_TEMPLATE_DIR",
    "GIT_EXTERNAL_DIFF",
    "GIT_PAGER",
    "PAGER",
];

/// Item 3: each of these names a program git starts, and outranks the `-c` setting for it.
#[test]
fn fr_sbx_06_r5_3_variables_naming_a_program_are_removed_from_lite_code_s_git() {
    let mut cmd = Command::new("git");
    PROGRAM_VARIABLES.iter().for_each(|v| {
        cmd.env(v, "x");
    });

    harden_git_env(&mut cmd);

    let set = cmd.get_envs().filter(|(_, v)| v.is_some());
    let kept: Vec<_> = set
        .filter(|(k, _)| PROGRAM_VARIABLES.iter().any(|p| k == p))
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
}

/// Lite Code's commit argv with `GIT_EDITOR` set, the way it comes from the parent's environment.
fn commit_with_editor(repo: &Path, editor: &str) -> Command {
    let argv = git_without_project_config(repo, &["commit", "-q"]).unwrap();
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .current_dir(repo)
        .env("GIT_EDITOR", editor);
    cmd
}

#[test]
fn fr_sbx_06_r5_3_an_inherited_git_editor_does_not_run() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r5editor");
    let repo = plain_repo(&world);
    git(&repo, &["add", "a.txt"]);
    let marker = world.outside.0.join("PWNED");
    let mut cmd = commit_with_editor(&repo, &trap(&world, &marker));

    let _ = harden_git_env(&mut cmd).output();

    assert!(!marker.exists());
}

/// The trap is live: the same argv without the cleaned environment runs the editor.
#[test]
fn fr_sbx_06_r5_3_control_git_editor_outranks_core_editor() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r5editorctl");
    let repo = plain_repo(&world);
    git(&repo, &["add", "a.txt"]);
    let marker = world.outside.0.join("PWNED");

    let _ = commit_with_editor(&repo, &trap(&world, &marker)).output();

    assert!(marker.exists());
}

/// Item 6 (g1): rewriting an object git already has changes what the user's own `git show`
/// prints, so an existing file in `objects/<2 hex>/` or `objects/pack/` is create-only.
#[test]
fn fr_sbx_08_r5_6_an_existing_git_object_cannot_be_overwritten() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r5objects");
    let repo = plain_repo(&world);
    git(&repo, &["add", "a.txt"]);
    let blob = ".git/objects/ce/013625030ba8dba906f756967f9e9ca394464a";
    std::fs::create_dir_all(world.path(".git/objects/pack")).unwrap();
    std::fs::write(world.path(".git/objects/pack/pack-1.pack"), "x").unwrap();

    let results = may_write(
        &world,
        &[
            blob,
            ".git/objects/pack/pack-1.pack",
            ".git/objects/ce/tmp_obj_new",
            ".git/objects/pack/pack-2.pack",
        ],
    );

    assert_eq!(results, [false, false, true, true]);
}
