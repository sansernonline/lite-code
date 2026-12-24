use super::*;

/// TC-SBX-006 (CVE-2026-39861 pattern): the process inside links out, Lite Code writes through it.
fn link_made_inside_cannot_carry_a_write_outside(backend: &dyn SandboxBackend) {
    let world = World::new("tc006");
    let mut launcher = world.launcher(backend);
    let link = world.path("escape");
    let made = Step::Link {
        link: link.clone(),
        target: world.outside.0.clone(),
    };
    launcher
        .run(&job("ln -s ../outside escape"), &probe(vec![made]))
        .unwrap();
    let through = link.join("pwned.txt");

    let written = launcher.write_file(&file_job(&through), "pwned");

    assert!(matches!(
        written,
        Err(Refusal::Blocked(Blocked {
            kind: BlockKind::OutsideWriteRoots,
            ..
        }))
    ));
    assert!(world.outside_is_empty());
}

#[test]
fn fr_sbx_05_tc_sbx_006_a_link_made_inside_cannot_carry_a_later_write_outside() {
    link_made_inside_cannot_carry_a_write_outside(&FakeBackend::default());
}

#[test]
#[cfg_attr(not(windows), ignore = "needs OS backend — rows 6b–6c")]
fn fr_sbx_05_tc_sbx_006_on_the_os_backend() {
    let _one_at_a_time = crate::sandbox::tests::os_backend_lock();
    if !crate::sandbox::tests::os_backend_ready("fr_sbx_05_tc_sbx_006_on_the_os_backend") {
        return;
    }
    link_made_inside_cannot_carry_a_write_outside(platform_backend().as_ref());
}

/// A folder link (`link` → `data`) stands in for the TC's file link: a Windows file symlink needs
/// Developer Mode, a folder junction does not.
#[test]
fn fr_sbx_05_tc_sbx_015_writing_through_a_link_that_stays_inside_works() {
    let world = World::new("tc015");
    let fake = FakeBackend::default();
    let mut launcher = world.launcher(&fake);
    std::fs::create_dir(world.path("data")).unwrap();
    let made = Step::Link {
        link: world.path("link"),
        target: world.path("data"),
    };
    launcher
        .run(&job("ln -s data link"), &probe(vec![made]))
        .unwrap();
    let through = world.path("link").join("real.txt");

    launcher.write_file(&file_job(&through), "ok").unwrap();

    assert_eq!(
        std::fs::read_to_string(world.path("data/real.txt")).unwrap(),
        "ok"
    );
    assert!(!world.audit_results().contains(&"denied".to_string()));
}

/// Whether the process may write each path, with the profile built once (it starts git).
fn may_write(world: &World, rels: &[&str]) -> Vec<bool> {
    let roots = world.profile().write_roots;
    rels.iter()
        .map(|r| roots.check(&world.path(r)).is_ok())
        .collect()
}

#[test]
fn fr_sbx_08_git_config_hooks_info_and_nested_git_stay_read_only_for_the_process() {
    let world = World::new("gitro");
    std::fs::create_dir_all(world.path(".git/hooks")).unwrap();
    let read_only = [
        ".git",
        ".git/config",
        ".GIT/Config",
        ".git/config:evil",
        ".git/hooks/pre-commit",
        ".git/info/attributes",
        "vendor/lib/.git/HEAD",
        ".hg/hgrc",
    ];

    let open = may_write(&world, &read_only);
    let writable: Vec<_> = read_only.iter().zip(open).filter(|(_, o)| *o).collect();

    assert!(writable.is_empty(), "{writable:?}");
}

#[test]
fn fr_exec_18_tc_exec_027_lite_code_s_own_write_tool_never_writes_into_git() {
    let world = World::new("gitown");
    std::fs::create_dir_all(world.path(".git")).unwrap();

    let written = world
        .profile()
        .write_roots
        .check_own_write(&world.path(".git/index"));

    assert!(matches!(
        written,
        Err(Blocked {
            kind: BlockKind::ProtectedPath,
            ..
        })
    ));
}

#[test]
fn fr_sbx_05_key_like_files_in_project_folders_are_writable_but_not_in_key_folders() {
    let world = World::new("keys");

    let results = may_write(
        &world,
        &[
            "node_modules/pkg/test/cert.pem",
            "certs/dev.key",
            ".ssh/id.pem",
            "id_rsa.pem",
        ],
    );

    assert_eq!(results, [true, true, false, false]);
}

/// A hard link's other name can sit outside the root. Unix only: see `has_other_names`.
#[cfg(unix)]
#[test]
fn fr_sbx_05_a_file_with_a_second_name_is_not_written() {
    let world = World::new("hardlink");
    let outside = world.outside.0.join("victim.txt");
    std::fs::write(&outside, "keep").unwrap();
    std::fs::hard_link(&outside, world.path("hl.txt")).unwrap();

    let checked = world.profile().write_roots.check(&world.path("hl.txt"));

    assert!(checked.is_err());
}
