//! Review round 2: what the process may write inside a repository folder (G1–G3, G6) and the
//! same answer read from `FsRules` alone, the way an OS backend reads it.
use super::vcs::{git, git_turn, plain_repo};
use super::*;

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

#[test]
fn fr_sbx_05_everything_git_add_commit_branch_and_checkout_write_stays_open() {
    let world = World::new("gitallow");
    std::fs::create_dir_all(world.path(".git/objects")).unwrap();
    let open = [
        ".git/index",
        ".git/index.lock",
        ".git/HEAD",
        ".git/HEAD.lock",
        ".git/ORIG_HEAD",
        ".git/FETCH_HEAD",
        ".git/COMMIT_EDITMSG",
        ".git/objects/ab/cdef",
        ".git/refs/heads/main",
        ".git/refs/heads/main.lock",
        ".git/logs/HEAD",
        ".git/logs/refs/heads/main",
    ];

    let writable = writable_of(&world, &open);

    assert_eq!(writable.len(), open.len(), "{writable:?}");
}

/// G1 (`commondir` points git at a planted config) and G3 (a submodule's own config and hooks).
#[test]
fn fr_sbx_08_g1_g3_the_rest_of_the_root_s_git_is_read_only() {
    let world = World::new("gitdeny");
    std::fs::create_dir_all(world.path(".git/objects")).unwrap();
    let closed = [
        ".git/commondir",
        ".git/config.lock",
        ".git/config.worktree",
        ".git/description",
        ".git/gitdir",
        ".git/modules/x/config",
        ".git/modules/x/hooks/pre-commit",
        ".git/worktrees/w/commondir",
        ".git/rebase-merge/git-rebase-todo",
        ".git/sequencer/todo",
        ".git/objects:x",
        ".git/index:x",
    ];

    let writable = writable_of(&world, &closed);

    assert!(writable.is_empty(), "{writable:?}");
}

/// G2: `src/` given `HEAD` + `objects/` + `refs/` is a bare repository git finds from `src/lib`.
#[test]
fn fr_sbx_08_g2_the_last_part_of_a_bare_repository_shape_is_refused() {
    let world = World::new("bare");
    std::fs::create_dir_all(world.path("a/objects")).unwrap();
    std::fs::create_dir_all(world.path("a/refs")).unwrap();
    put(&world, "b/HEAD", "ref: refs/heads/main\n");
    put(&world, "b/config", "");
    put(&world, "c/HEAD", "ref: refs/heads/main\n");
    let refused = [
        "a/HEAD",
        "a/config",
        "a/commondir",
        "a/gitdir",
        "a/head.",
        "b/objects/x",
        "b/refs",
        "c/commondir",
    ];

    let writable = writable_of(&world, &refused);

    assert!(writable.is_empty(), "{writable:?}");
}

#[test]
fn fr_sbx_05_g2_ordinary_files_named_like_git_parts_stay_writable() {
    let world = World::new("bareok");
    std::fs::create_dir_all(world.path("a/objects")).unwrap();
    put(&world, "c/HEAD", "x");

    let results = may_write(&world, &["a/HEAD", "a/src/main.rs", "c/config", "d/refs/x"]);

    assert_eq!(results, [true; 4]);
}

/// G6 (husky): the hooks folder the repository's config names runs on the user's next commit.
#[test]
fn fr_sbx_08_g6_the_hooks_folder_named_in_the_repository_config_is_read_only() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("husky");
    let repo = plain_repo(&world);
    git(&repo, &["config", "core.hooksPath", ".husky/_"]);

    let results = may_write(
        &world,
        &[".husky/_/pre-commit", ".husky/pre-commit", "src/a.rs"],
    );

    assert_eq!(results, [false, false, true]);
}

#[test]
fn fr_sbx_05_g6_without_a_hooks_setting_husky_files_are_ordinary_files() {
    let world = World::new("nohusky");
    put(&world, ".git/config", "[core]\n\tbare = false\n");

    assert!(process_may_write(&world, ".husky/pre-commit"));
}

#[test]
fn fr_sbx_05_the_git_allow_list_is_data_an_os_backend_can_enforce() {
    let Some(_turn) = git_turn() else {
        eprintln!("skipped: git is not on PATH");
        return;
    };
    let world = World::new("gitrules");
    let repo = plain_repo(&world);
    git(&repo, &["config", "core.hooksPath", ".husky/_"]);
    let root = world.ws.0.canonicalize().unwrap();
    let git_dir = root.join(".git");

    let rules = world.profile().write_roots.rules();

    assert_eq!(rules.writable_roots, std::slice::from_ref(&root));
    let read_only = [
        git_dir.clone(),
        git_dir.join("objects").join("info").join("alternates"),
        git_dir.join("refs").join("replace"),
        root.join(".husky").join("_"),
        root.join(".husky"),
    ];
    assert!(read_only
        .iter()
        .all(|p| rules.read_only_subpaths.contains(p)));
    assert!(rules.writable_in_git.contains(&git_dir.join("objects")));
    assert!(rules.writable_in_git.contains(&git_dir.join("index.lock")));
    assert!(!rules.writable_in_git.contains(&git_dir.join("config")));
    assert_eq!(
        rules.writable_in_git_patterns,
        [git_dir.join("next-index-*.lock")]
    );
}

/// Item 4: a backend that reads only `FsRules` refuses what `check` refuses.
#[test]
fn fr_sbx_05_fs_rules_alone_refuse_what_check_refuses() {
    let world = World::new("rulesall");
    std::fs::create_dir_all(world.path(".git/objects")).unwrap();
    let rules = world.profile().write_roots.rules();
    let root = world.ws.0.canonicalize().unwrap();
    let paths = [
        ".git/config",
        ".git/modules/x/config",
        ".hg/hgrc",
        ".svn/x",
        ".bzr/x",
        ".jj/x",
        "vendor/lib/.git/HEAD",
        ".litecode/hooks.json",
        ".npmrc",
        "pkg/.npmrc",
        ".cargo/config",
        ".cargo/config.toml",
        ".ssh/id.pem",
        "id_rsa",
        "id_rsa.pem",
        ".bashrc",
        ".git/objects/ab/cd",
        "src/main.rs",
        "certs/dev.key",
        "node_modules/pkg/test/cert.pem",
    ];

    let open = may_write(&world, &paths);
    let disagree: Vec<_> = paths
        .iter()
        .zip(open)
        .filter(|(p, open)| rules.is_read_only(&root.join(p)) == *open)
        .collect();

    assert!(disagree.is_empty(), "{disagree:?}");
}

/// The name list is a copy of the policy's; every name in it must be one `check` refuses.
#[test]
fn fr_sbx_05_every_read_only_name_in_fs_rules_is_refused_by_check() {
    let world = World::new("rulesnames");
    let rules = world.profile().write_roots.rules();

    let paths: Vec<String> = rules
        .read_only_names
        .iter()
        .map(|n| format!("sub/{n}/x"))
        .collect();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let writable = may_write(&world, &paths);
    let open: Vec<_> = paths.iter().zip(writable).filter(|(_, o)| *o).collect();

    assert!(!rules.read_only_names.is_empty());
    assert!(open.is_empty(), "{open:?}");
}
