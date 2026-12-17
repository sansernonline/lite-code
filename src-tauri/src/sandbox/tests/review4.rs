//! Review round 4: config files the repository config includes, transports that start a program
//! from config, and how often building a profile starts git.
use super::vcs::{git, git_turn, lite_git, plain_repo, trap};
use super::*;

fn may_write(world: &World, rels: &[&str]) -> Vec<bool> {
    let roots = world.profile().write_roots;
    rels.iter()
        .map(|r| roots.check(&world.path(r)).is_ok())
        .collect()
}

fn append_git_config(repo: &Path, text: &str) {
    let config = repo.join(".git/config");
    let mut all = std::fs::read_to_string(&config).unwrap();
    all.push_str(text);
    std::fs::write(config, all).unwrap();
}

/// Item 1: an included file can set `core.hooksPath` or `core.fsmonitor` for the user's next git.
/// `.gitmodules` stays writable: git refuses `update = !command` from it.
#[test]
fn fr_sbx_08_r4_1_config_files_the_repository_config_includes_are_read_only() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r4include");
    let repo = plain_repo(&world);
    append_git_config(
        &repo,
        "[Include]\n\tPath = \"../shared.gitconfig\" ; note\n[includeIf \"gitdir:**\"] path = ../conf/extra.cfg\n",
    );
    std::fs::write(
        repo.join("shared.gitconfig"),
        "[include]\n\tpath = nested.cfg\n",
    )
    .unwrap();

    let results = may_write(
        &world,
        &[
            "shared.gitconfig",
            "conf/extra.cfg",
            "nested.cfg",
            ".gitmodules",
            "src/a.rs",
        ],
    );

    assert_eq!(results, [false, false, false, true, true]);
}

/// Item 1: a work tree's `.git` file leads to the common folder, whose config is read too.
#[test]
fn fr_sbx_08_r4_1_the_common_folder_s_config_includes_are_read_only() {
    let world = World::new("r4common");
    let common = world.path("common");
    std::fs::create_dir_all(common.join("worktrees/wt")).unwrap();
    std::fs::write(common.join("config"), "[include]\n\tpath = ../inc.cfg\n").unwrap();
    std::fs::write(common.join("worktrees/wt/commondir"), "../..\n").unwrap();
    let wt = common.join("worktrees/wt").display().to_string();
    std::fs::write(world.path(".git"), format!("gitdir: {wt}\n")).unwrap();

    let results = may_write(&world, &["inc.cfg", "other.cfg"]);

    assert_eq!(results, [false, true]);
}

/// Item 2: git reads `-c` last and keeps the first `core.gitProxy`, so only refusing the `git://`
/// transport stops a planted proxy program.
#[test]
fn fr_sbx_06_r4_2_a_planted_git_proxy_does_not_run() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r4proxy");
    let repo = plain_repo(&world);
    let marker = world.outside.0.join("PWNED");
    git(&repo, &["config", "core.gitProxy", &trap(&world, &marker)]);

    let out = lite_git(&repo, &["ls-remote", "git://127.0.0.1:9/x"]);

    assert!(!out.status.success());
    assert!(!marker.exists());
}

/// The trap is live: plain git does start the planted proxy.
#[test]
fn fr_sbx_06_r4_2_control_plain_git_runs_the_planted_proxy() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r4proxyctl");
    let repo = plain_repo(&world);
    let marker = world.outside.0.join("PWNED");
    git(&repo, &["config", "core.gitProxy", &trap(&world, &marker)]);

    let _ = std::process::Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["ls-remote", "git://127.0.0.1:9/x"])
        .output();

    assert!(marker.exists());
}

#[test]
fn fr_sbx_06_r4_2_the_argv_switches_off_program_settings_from_any_scope() {
    let world = World::new("r4argv");

    let argv = git_without_project_config(&world.ws.0, &["status"]).unwrap();

    let wanted = [
        "protocol.git.allow=never",
        "uploadpack.packObjectsHook=",
        "core.askPass=",
    ];
    let missing: Vec<_> = wanted
        .iter()
        .filter(|w| !argv.iter().any(|a| a == *w))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn nfr_perf_07_r4_building_a_profile_outside_a_repository_starts_no_git() {
    let world = World::new("r4spawn0");
    let before = git_spawns();

    let _ = world.profile();

    assert_eq!(git_spawns() - before, 0);
}

/// One `git config` read for the hooks folder; none of the include reading starts git.
#[test]
fn nfr_perf_07_r4_building_a_profile_in_a_repository_starts_git_once() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("r4spawn1");
    let repo = plain_repo(&world);
    append_git_config(&repo, "[include]\n\tpath = ../shared.gitconfig\n");
    let before = git_spawns();

    let _ = world.profile();

    assert_eq!(git_spawns() - before, 1);
}
