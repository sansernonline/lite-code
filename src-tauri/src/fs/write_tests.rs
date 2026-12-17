use super::tests::{Fixture, NOW};
use super::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

fn checksums(paths: &[PathBuf]) -> Vec<u64> {
    let hash = |p: &PathBuf| {
        let mut h = DefaultHasher::new();
        std::fs::read(p).unwrap().hash(&mut h);
        h.finish()
    };
    paths.iter().map(hash).collect()
}

fn files(dir: &Path, count: usize) -> Vec<PathBuf> {
    let make = |i| {
        let path = dir.join(format!("f{i}.txt"));
        std::fs::write(&path, format!("line {i}\n")).unwrap();
        path
    };
    (0..count).map(make).collect()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn fr_fs_05_tc_fs_009_deny_after_reading_the_diff_leaves_the_file_untouched_and_tells_the_agent() {
    let f = Fixture::new("fs-009");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::RwAsk, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);
    let path = dir.join("app.ts");

    let pending = f
        .access
        .propose_write(&s, &path, b"export const key = 2;\n".to_vec())
        .unwrap();
    let shows_change = pending.diff == "-export const key = 1;\n+export const key = 2;\n";
    let denied = f.access.decide_write(&s, pending, Decision::Deny);

    let told = matches!(denied, Err(FsError::Denied(r)) if r == messages::WRITE_REJECTED);
    assert!(shows_change && told && read(&path) == "export const key = 1;\n");
}

#[test]
fn fr_fs_06_tc_fs_010_rollback_returns_all_three_files_of_the_round_by_checksum() {
    let f = Fixture::new("fs-010");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);
    let paths = files(&dir, 3);
    let before = checksums(&paths);

    paths
        .iter()
        .for_each(|p| f.access.write(&s, p, b"changed").unwrap());
    let restored = f.access.rollback(&s).unwrap().restored;

    assert_eq!((restored, checksums(&paths)), (3, before));
}

#[cfg(windows)]
#[test]
fn fr_fs_06_tc_fs_027_locked_file_write_fails_with_reason_and_keeps_the_original() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    let f = Fixture::new("fs-027");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    let path = dir.join("report.txt");
    std::fs::write(&path, "old").unwrap();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)
        .unwrap();

    let written = f.access.write(&f.session("conv-1", NOW), &path, b"new");
    drop(lock);

    let explained = matches!(&written, Err(FsError::WriteFailed(m))
        if m.starts_with("เขียน report.txt ไม่สำเร็จ: ") && m.ends_with("— ไฟล์เดิมยังไม่ถูกแก้ ลองใหม่หลังแก้สาเหตุ"));
    assert!(explained && read(&path) == "old", "{written:?}");
}

#[test]
fn fr_exec_14_tc_exec_021_a_command_group_on_5_files_rolls_back_as_one() {
    let f = Fixture::new("exec-021");
    let dir = f.folder("project");
    let paths = files(&dir, 5);
    let before = checksums(&paths);

    f.checkpoint.save_all(&paths).unwrap();
    paths
        .iter()
        .for_each(|p| std::fs::write(p, "edited by the command").unwrap());
    let restored = f
        .access
        .rollback(&f.session("conv-1", NOW))
        .unwrap()
        .restored;

    assert_eq!((restored, checksums(&paths)), (5, before));
}

#[test]
fn fr_exec_14_tc_exec_030_rollback_text_says_only_local_files_come_back() {
    let text = messages::CHECKPOINT_SCOPE;

    assert!(text.contains("ย้อนคืนได้เฉพาะไฟล์ในเครื่อง"));
}

#[test]
fn fr_exec_14_tc_exec_045_disk_full_checkpoint_runs_nothing_and_changes_no_file() {
    let mut f = Fixture::new("exec-045");
    let full = |_: &Path, _: &Path| Err(std::io::ErrorKind::StorageFull.into());
    f.checkpoint = Checkpoint::new(f.dir.0.join("cp")).with_copy(full);
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    let paths = files(&dir, 5);
    let before = checksums(&paths);

    let group = f.checkpoint.save_all(&paths);
    let write = f.access.write(&f.session("conv-1", NOW), &paths[0], b"x");

    let message = "สร้างจุดกู้คืนไม่ได้ (พื้นที่ดิสก์ไม่พอ) จึงไม่รันคำสั่งที่จะแก้ไฟล์ — เว้นพื้นที่ แล้วลองใหม่";
    let refused = matches!(write, Err(FsError::Denied(m)) if m == message);
    assert!(group == Err(message.into()) && refused && checksums(&paths) == before);
}

#[test]
fn fr_nfr_use_02_tc_nfr_016_every_write_path_is_asked_or_checkpointed() {
    let f = Fixture::new("nfr-016");
    let free = f.folder("free");
    let asked = f.folder("asked");
    f.grant(&free, GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    f.grant(&asked, GrantLevel::RwAsk, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);

    f.access.write(&s, &free.join("app.ts"), b"x").unwrap();
    let direct = f.access.write(&s, &asked.join("app.ts"), b"x");
    let pending = f
        .access
        .propose_write(&s, &asked.join("app.ts"), b"y".to_vec())
        .unwrap();
    f.access
        .decide_write(&s, pending, Decision::Approve)
        .unwrap();

    let saved = f.checkpoint.files() == [free.join("app.ts"), asked.join("app.ts")];
    assert!(saved && matches!(direct, Err(FsError::NeedsApproval)));
}

#[test]
fn fr_nfr_use_02_tc_nfr_071_three_approved_edits_restore_from_one_checkpoint_3_of_3() {
    let f = Fixture::new("nfr-071");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::RwAsk, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);
    let paths = files(&dir, 3);
    let before = checksums(&paths);

    for p in &paths {
        let pending = f.access.propose_write(&s, p, b"edited".to_vec()).unwrap();
        f.access
            .decide_write(&s, pending, Decision::Approve)
            .unwrap();
    }
    let in_checkpoint = f.checkpoint.files().len();
    f.access.rollback(&s).unwrap();

    assert_eq!((in_checkpoint, checksums(&paths)), (3, before));
}

#[test]
fn fr_fs_01_tc_fs_020_other_folder_and_dot_dot_escape_are_refused_and_audited() {
    let f = Fixture::new("fs-020");
    let a = f.folder("a");
    let b = f.folder("b");
    f.grant(&a, GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);

    let other = f.access.read(&s, &b.join("app.ts"));
    let escape = f.access.read(&s, &a.join("..").join("b").join("app.ts"));

    let rows = f.store.audit_events().unwrap();
    let audited = rows.iter().filter(|r| r.result == "denied").count() == 2;
    assert!(
        matches!(
            (other, escape),
            (Err(FsError::Denied(_)), Err(FsError::Denied(_)))
        ) && audited
    );
}

#[test]
fn fr_fs_02_tc_fs_024_missing_path_is_not_granted_and_says_why() {
    let f = Fixture::new("fs-024");
    let missing = f.dir.0.join("no-such-dir");
    let new = NewGrant {
        path: &missing,
        level: GrantLevel::ReadOnly,
        expiry: GrantExpiry::OneHour,
        conversation_id: None,
        local_only: false,
    };

    let made = f.access.add_grant(&f.session("conv-1", NOW), new);

    let expected = messages::path_not_found(&missing.to_string_lossy());
    let refused = matches!(made, Err(FsError::Denied(m)) if m == expected);
    assert!(refused && f.access.grants().list(NOW).is_empty());
}

#[test]
fn fr_fs_03_tc_fs_025_normal_file_reads_in_full_while_env_stays_refused() {
    let f = Fixture::new("fs-025");
    let dir = f.folder("project");
    std::fs::write(dir.join("readme.md"), "# Read me\nline 2\n").unwrap();
    std::fs::write(dir.join(".env"), "A=1\n").unwrap();
    f.grant(&dir, GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);

    let readme = f.access.read(&s, &dir.join("readme.md")).unwrap();
    let env = f.access.read(&s, &dir.join(".env"));

    assert!(readme == b"# Read me\nline 2\n" && matches!(env, Err(FsError::Denied(_))));
}

#[test]
fn fr_fs_07_tc_fs_028_one_read_adds_one_audit_row_with_time_actor_path_result() {
    let f = Fixture::new("fs-028");
    let dir = f.folder("project");
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    f.grant(&dir, GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);

    f.access
        .read(&f.session("conv-1", NOW), &dir.join("a.txt"))
        .unwrap();

    let rows = f.store.audit_events().unwrap();
    let row = &rows[0];
    let complete = row.ts > 0 && row.actor_ref.as_deref() == Some("agent-1") && row.result == "ok";
    assert!(
        rows.len() == 1 && complete && row.target.as_deref().is_some_and(|t| t.ends_with("a.txt"))
    );
}

#[test]
fn fr_fs_10_tc_fs_031_revoking_one_folder_leaves_the_other_working_and_is_audited() {
    let f = Fixture::new("fs-031");
    let a = f.folder("a");
    let b = f.folder("b");
    let s = f.session("conv-1", NOW);
    let new = |path| NewGrant {
        path,
        level: GrantLevel::ReadOnly,
        expiry: GrantExpiry::UntilRevoked,
        conversation_id: None,
        local_only: false,
    };
    let id_a = f.access.add_grant(&s, new(&a)).unwrap();
    f.access.add_grant(&s, new(&b)).unwrap();

    f.access.revoke_grant(&s, &id_a).unwrap();
    let read_b = f.access.read(&s, &b.join("app.ts"));

    let active = f
        .access
        .grants()
        .list(NOW)
        .into_iter()
        .filter(|v| v.status == GrantStatus::Active)
        .count();
    let changes = f
        .store
        .audit_events()
        .unwrap()
        .iter()
        .filter(|r| r.category == "grant_change")
        .count();
    assert!(read_b.is_ok() && active == 1 && changes == 3);
}

#[test]
fn fr_fs_11_tc_fs_032_protected_git_path_is_not_granted() {
    let f = Fixture::new("fs-032");
    let git = f.folder(".git");
    let new = NewGrant {
        path: &git,
        level: GrantLevel::RwAsk,
        expiry: GrantExpiry::UntilRevoked,
        conversation_id: None,
        local_only: false,
    };

    let made = f.access.add_grant(&f.session("conv-1", NOW), new);

    let refused = matches!(made, Err(FsError::Denied(m)) if m == messages::PROTECTED_GRANT);
    assert!(refused && f.access.grants().list(NOW).is_empty());
}

#[test]
fn fr_fs_03_tc_fs_005_shell_read_of_env_by_backslash_path_or_input_redirect_is_refused() {
    let commands = [
        r"type config\.env",
        "node app.js < .env",
        r"cat C:\work\app\.env.local",
    ];

    let caught = commands
        .iter()
        .filter(|c| command_reads_secret(c, Path::new(".")).is_some())
        .count();

    assert_eq!(caught, 3);
}

#[test]
fn fr_fs_03_tc_fs_005_plain_commands_are_not_mistaken_for_secret_reads() {
    let caught = command_reads_secret("node app.js < input.txt", Path::new("."));

    assert!(caught.is_none());
}
