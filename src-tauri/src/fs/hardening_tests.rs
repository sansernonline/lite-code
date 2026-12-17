//! Security-gate round 1 on row 8: each test pins one finding.
use super::tests::{Fixture, NOW};
use super::*;
use std::path::Path;

const EMAIL: &str = "somchai.k@example.co.th";

fn grant(f: &Fixture, path: &Path, local_only: bool) -> String {
    let new = NewGrant {
        path,
        level: GrantLevel::RwNoask,
        expiry: GrantExpiry::UntilRevoked,
        conversation_id: None,
        local_only,
    };
    f.access.grants().create(new, NOW).unwrap()
}

#[test]
fn fr_fs_13_local_only_parent_still_blocks_cloud_under_a_deeper_grant_without_it() {
    let f = Fixture::new("sec-local-parent");
    let parent = f.folder("private");
    let child = parent.join("sub");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(child.join("notes.txt"), "plan\n").unwrap();
    grant(&f, &parent, true);
    grant(&f, &child, false);

    let sent = f.access.send_to_model(
        &f.session("conv-1", NOW),
        &child.join("notes.txt"),
        DataRoute::Cloud,
    );

    assert!(matches!(sent, Err(FsError::Denied(_))));
}

#[test]
fn fr_fs_04_cloud_search_masks_lines_and_drops_hits_from_local_only_folders() {
    let f = Fixture::new("sec-search-cloud");
    let root = f.folder("root");
    let private = root.join("private");
    std::fs::create_dir_all(&private).unwrap();
    std::fs::write(root.join("a.txt"), format!("mail {EMAIL}\n")).unwrap();
    std::fs::write(private.join("b.txt"), "mail hidden@example.com\n").unwrap();
    grant(&f, &root, false);
    grant(&f, &private, true);

    let hits = f
        .access
        .search(&f.session("conv-1", NOW), &root, "mail", DataRoute::Cloud)
        .unwrap()
        .hits;

    let lines: Vec<_> = hits.iter().map(|h| h.line.as_str()).collect();
    assert_eq!(lines, vec!["mail [email]"]);
}

#[cfg(windows)]
#[test]
fn fr_fs_06_rollback_skips_a_folder_swapped_for_a_junction_after_save() {
    let f = Fixture::new("sec-junction");
    let ws = f.folder("ws");
    let outside = f.folder("outside");
    let j = ws.join("j");
    std::fs::create_dir_all(&j).unwrap();
    std::fs::write(j.join("keep.txt"), "orig").unwrap();
    std::fs::write(outside.join("keep.txt"), "outside").unwrap();
    std::fs::write(outside.join("new.txt"), "outside").unwrap();
    grant(&f, &ws, false);
    let s = f.session("conv-1", NOW);
    f.access.write(&s, &j.join("keep.txt"), b"changed").unwrap();
    f.access.write(&s, &j.join("new.txt"), b"made").unwrap();
    std::fs::rename(&j, ws.join("j-old")).unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&j)
        .arg(&outside)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");

    let restored = f.access.rollback(&s).unwrap();

    let untouched = std::fs::read_to_string(outside.join("keep.txt")).unwrap() == "outside"
        && outside.join("new.txt").exists();
    assert!(untouched && restored.restored == 0 && restored.skipped.len() == 2);
}

#[test]
fn fr_fs_10_revoke_holds_even_when_its_audit_row_fails() {
    let f = Fixture::new("sec-revoke");
    let dir = f.folder("project");
    let id = grant(&f, &dir, false);
    f.store
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_audit BEFORE INSERT ON audit_events BEGIN SELECT RAISE(ABORT, 'x'); END;",
        )
        .unwrap();

    let result = f.access.revoke_grant(&f.session("conv-1", NOW), &id);

    let status = f.access.grants().list(NOW)[0].status;
    assert!(matches!(result, Err(FsError::Audit(_))) && status == GrantStatus::Revoked);
}

#[cfg(windows)]
#[test]
fn fr_fs_03_shell_read_of_env_by_its_8_3_short_name_is_refused() {
    let f = Fixture::new("sec-short");
    let dir = f.folder("project");
    let env = dir.join(".env");
    std::fs::write(&env, "KEY=x\n").unwrap();
    let script = format!(
        "(New-Object -ComObject Scripting.FileSystemObject).GetFile('{}').ShortPath",
        env.display()
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .unwrap();
    let short = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(!short.ends_with(".env"), "8.3 names are off here: {short}");

    let caught = command_reads_secret(&format!("type {short}"), &dir);

    assert!(caught.is_some());
}

#[cfg(unix)]
#[test]
fn fr_fs_03_hard_link_to_env_under_another_name_is_refused() {
    let f = Fixture::new("sec-hardlink");
    let dir = f.folder("project");
    std::fs::write(dir.join(".env"), "KEY=x\n").unwrap();
    std::fs::hard_link(dir.join(".env"), dir.join("notes.txt")).unwrap();
    grant(&f, &dir, false);

    let read = f
        .access
        .read(&f.session("conv-1", NOW), &dir.join("notes.txt"));

    assert!(matches!(read, Err(FsError::Denied(_))));
}

#[test]
fn fr_fs_04_thai_id_after_an_underscore_is_masked() {
    let masked = mask("id_3101700123456");

    assert_eq!(masked.text, "id_[thai-id]");
}

// Security-gate round 2.

/// Split so secret scanners do not flag the source file.
const PEM: &str = concat!(
    "-----BEGIN RSA PRI",
    "VATE KEY-----\nMIIEowIBAAKCAQEAbodyLineOne\nZZbodyLineTwoQQ\n-----END RSA PRI",
    "VATE KEY-----\n"
);

#[test]
fn fr_fs_04_cloud_search_never_returns_a_pem_body_line_from_a_plain_named_file() {
    let f = Fixture::new("sec2-pem");
    let root = f.folder("root");
    std::fs::write(root.join("config.txt"), format!("name = app\n{PEM}")).unwrap();
    grant(&f, &root, false);

    let found = f
        .access
        .search(
            &f.session("conv-1", NOW),
            &root,
            "bodyLine",
            DataRoute::Cloud,
        )
        .unwrap();

    assert!(found.hits.iter().all(|h| !h.line.contains("bodyLine")));
}

#[test]
fn fr_fs_04_search_refuses_an_empty_needle() {
    let f = Fixture::new("sec2-empty");
    let root = f.folder("root");
    grant(&f, &root, false);

    let found = f
        .access
        .search(&f.session("conv-1", NOW), &root, "", DataRoute::OnDevice);

    assert!(matches!(found, Err(FsError::Denied(_))));
}

#[test]
fn fr_fs_04_search_stops_at_the_hit_cap_and_says_so() {
    let f = Fixture::new("sec2-cap");
    let root = f.folder("root");
    std::fs::write(root.join("many.txt"), "x\n".repeat(MAX_SEARCH_HITS + 5)).unwrap();
    grant(&f, &root, false);

    let found = f
        .access
        .search(&f.session("conv-1", NOW), &root, "x", DataRoute::OnDevice)
        .unwrap();

    assert!(found.hits.len() == MAX_SEARCH_HITS && found.is_truncated);
}

#[cfg(windows)]
#[test]
fn fr_fs_03_relative_8_3_name_is_resolved_against_the_command_cwd() {
    let f = Fixture::new("sec2-short-rel");
    let dir = f.folder("project");
    let env = dir.join(".env");
    std::fs::write(&env, "KEY=x\n").unwrap();
    let script = format!(
        "(New-Object -ComObject Scripting.FileSystemObject).GetFile('{}').ShortName",
        env.display()
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .unwrap();
    let short = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(
        !short.is_empty() && short != ".env",
        "8.3 names are off here: {short}"
    );

    let caught = f
        .access
        .check_command(&f.session("conv-1", NOW), &format!("type {short}"), &dir)
        .unwrap();

    assert!(caught.is_some());
}
