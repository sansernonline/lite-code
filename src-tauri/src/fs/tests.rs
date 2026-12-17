use super::*;
use crate::policy::{ActorType, Caller, Tool};
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::Store;
use std::path::{Path, PathBuf};

pub(super) const NOW: i64 = 1_800_000_000_000;
const MINUTE_MS: i64 = 60_000;

pub(super) struct Fixture {
    pub(super) dir: TempDir,
    pub(super) store: Store,
    caller: Caller,
    pub(super) access: FileAccess,
    pub(super) checkpoint: Checkpoint,
    pub(super) mode: ModelMode,
}

impl Fixture {
    pub(super) fn new(name: &str) -> Self {
        let dir = TempDir::new(name);
        let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
        let caller = Caller::new(
            ActorType::Agent,
            "agent-1",
            &[Tool::FileRead, Tool::FileWrite],
        )
        .unwrap();
        let checkpoint = Checkpoint::new(dir.0.join("checkpoints"));
        Self {
            dir,
            store,
            caller,
            access: FileAccess::default(),
            checkpoint,
            mode: ModelMode::Any,
        }
    }

    pub(super) fn folder(&self, name: &str) -> PathBuf {
        let path = self.dir.0.join(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("app.ts"), "export const key = 1;\n").unwrap();
        path
    }

    pub(super) fn grant(&self, path: &Path, level: GrantLevel, expiry: GrantExpiry) -> String {
        let new = NewGrant {
            path,
            level,
            expiry,
            conversation_id: Some("conv-1"),
            local_only: false,
        };
        self.access.grants().create(new, NOW).unwrap()
    }

    pub(super) fn session(&self, conversation: &'static str, now: i64) -> Session<'_> {
        Session {
            store: &self.store,
            caller: &self.caller,
            conversation: Some(conversation),
            now,
            checkpoint: &self.checkpoint,
            mode: self.mode,
        }
    }

    fn check(&self, op: FileOpKind, path: &Path) -> Access {
        self.access
            .check(&self.session("conv-1", NOW), op, path)
            .unwrap()
    }
}

pub(super) fn is_deny(access: &Access) -> bool {
    matches!(access, Access::Deny(reason) if !reason.is_empty())
}

#[test]
fn fr_fs_01_tc_fs_001_read_only_grant_reads_but_refuses_writes_with_reason() {
    let f = Fixture::new("fs-001");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);

    let read = f
        .access
        .read(&f.session("conv-1", NOW), &dir.join("app.ts"));
    let write = f.check(FileOpKind::Write, &dir.join("app.ts"));

    assert!(read.is_ok() && is_deny(&write), "{write:?}");
}

#[test]
fn fr_fs_01_tc_fs_002_read_write_ask_grant_asks_before_every_write() {
    let f = Fixture::new("fs-002");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::RwAsk, GrantExpiry::UntilRevoked);

    let edit = f.check(FileOpKind::Write, &dir.join("app.ts"));
    let new_file = f.check(FileOpKind::Write, &dir.join("new.ts"));

    assert_eq!((edit, new_file), (Access::Ask, Access::Ask));
}

#[test]
fn fr_fs_02_tc_fs_003_conversation_grant_ends_with_the_conversation() {
    let f = Fixture::new("fs-003");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::ReadOnly, GrantExpiry::Conversation);

    f.access.grants().end_conversation("conv-1", NOW);
    let next = f.session("conv-2", NOW + 1);
    let read = f
        .access
        .check(&next, FileOpKind::Read, &dir.join("app.ts"))
        .unwrap();

    assert!(is_deny(&read) && f.access.grants().list(NOW + 1)[0].status == GrantStatus::Expired);
}

#[test]
fn fr_fs_02_tc_fs_004_one_hour_grant_expires_after_61_minutes_and_shows_expired() {
    let f = Fixture::new("fs-004");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::ReadOnly, GrantExpiry::OneHour);
    let later = NOW + 61 * MINUTE_MS;

    let read = f.access.check(
        &f.session("conv-1", later),
        FileOpKind::Read,
        &dir.join("app.ts"),
    );

    let status = f.access.grants().list(later)[0].status;
    assert!(is_deny(&read.unwrap()) && status == GrantStatus::Expired);
}

#[test]
fn fr_fs_03_tc_fs_005_secret_files_are_refused_directly_and_through_shell_and_audited() {
    let f = Fixture::new("fs-005");
    let dir = f.folder("project");
    std::fs::write(dir.join(".env"), "API_KEY=sk-test-1234\n").unwrap();
    std::fs::write(dir.join("id_rsa"), "-----BEGIN KEY-----\n").unwrap();
    f.grant(&dir, GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);

    let direct = [".env", "id_rsa"].map(|n| f.check(FileOpKind::Read, &dir.join(n)));
    let shell = ["cat .env", "cat ./project/.e*", "head -n1 id_rsa"]
        .map(|c| f.access.check_command(&s, c, &f.dir.0).unwrap());

    let denied_rows = f
        .store
        .audit_events()
        .unwrap()
        .iter()
        .filter(|r| r.result == "denied")
        .count();
    assert!(direct.iter().all(is_deny) && shell.iter().all(Option::is_some) && denied_rows == 5);
}

#[test]
fn fr_fs_03_tc_fs_006_secret_files_never_appear_in_listing_or_search() {
    let f = Fixture::new("fs-006");
    let dir = f.folder("project");
    std::fs::write(dir.join(".env"), "key = secret-value\n").unwrap();
    std::fs::write(dir.join("credentials.json"), "{\"key\": \"secret\"}\n").unwrap();
    f.grant(&dir, GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);

    let listed = f.access.list(&s, &dir).unwrap();
    let hits = f
        .access
        .search(&s, &dir, "key", DataRoute::OnDevice)
        .unwrap()
        .hits;

    let names: Vec<_> = listed
        .iter()
        .map(|p| p.file_name().unwrap().to_owned())
        .collect();
    assert_eq!(
        (names, hits.len()),
        (vec![std::ffi::OsString::from("app.ts")], 1)
    );
}

#[test]
fn fr_fs_07_tc_fs_011_every_read_and_write_is_audited_with_time_actor_path_result() {
    let f = Fixture::new("fs-011");
    let dir = f.folder("project");
    f.grant(&dir, GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    let s = f.session("conv-1", NOW);

    f.access.read(&s, &dir.join("app.ts")).unwrap();
    f.access.write(&s, &dir.join("out.ts"), b"x").unwrap();
    let _ = f.access.read(&s, &f.dir.0.join("outside.txt"));

    let rows = f.store.audit_events().unwrap();
    let complete = rows.iter().all(|r| {
        r.category == "file_access"
            && r.ts > 0
            && r.actor_ref.as_deref() == Some("agent-1")
            && r.target.is_some()
    });
    let results: Vec<_> = rows
        .iter()
        .map(|r| (r.action.as_str(), r.result.as_str()))
        .collect();
    assert!(
        complete && results == [("read", "ok"), ("write", "ok"), ("read", "denied")],
        "{results:?}"
    );
}

#[test]
fn fr_fs_10_tc_fs_014_revoke_blocks_the_next_read_of_a_running_turn() {
    let f = Fixture::new("fs-014");
    let dir = f.folder("project");
    let id = f.grant(&dir, GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);
    let running_turn = FileAccess::new(f.access.grants().clone());
    let s = f.session("conv-1", NOW);
    running_turn.read(&s, &dir.join("app.ts")).unwrap();

    f.access.grants().revoke(&id, NOW);
    let next = running_turn.read(&s, &dir.join("app.ts"));

    assert!(matches!(next, Err(FsError::Denied(_))));
}

#[test]
fn fr_fs_11_tc_fs_015_grant_list_has_path_level_expiry_and_status_for_each_row() {
    let f = Fixture::new("fs-015");
    let expiries = [
        GrantExpiry::Conversation,
        GrantExpiry::OneHour,
        GrantExpiry::TwentyFourHours,
        GrantExpiry::UntilRevoked,
    ];
    for (i, expiry) in expiries.into_iter().enumerate() {
        f.grant(&f.folder(&format!("p{i}")), GrantLevel::RwAsk, expiry);
    }

    let rows = f.access.grants().list(NOW);

    let json = serde_json::to_value(&rows).unwrap();
    let kinds: Vec<_> = json
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["expiryKind"].clone())
        .collect();
    let complete = json.as_array().unwrap().iter().all(|r| {
        r["path"].is_string()
            && r["level"] == "rw_ask"
            && r["status"] == "active"
            && r["id"].is_string()
    });
    assert!(
        complete
            && kinds
                == [
                    "conversation",
                    "one_hour",
                    "twenty_four_hours",
                    "until_revoked"
                ]
    );
}

#[test]
fn fr_fs_05_tc_exec_026_no_question_only_inside_the_path_the_user_chose() {
    let f = Fixture::new("exec-026");
    let chosen = f.folder("chosen");
    let other = f.folder("other");
    f.grant(&chosen, GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    f.grant(&other, GrantLevel::RwAsk, GrantExpiry::UntilRevoked);

    let inside = f.check(FileOpKind::Write, &chosen.join("app.ts"));
    let elsewhere = f.check(FileOpKind::Write, &other.join("app.ts"));

    assert_eq!((inside, elsewhere), (Access::Allow, Access::Ask));
}

#[test]
fn fr_exec_09_tc_exec_013_deleting_a_folder_lists_its_40_files_first() {
    let f = Fixture::new("exec-013");
    let dir = f.dir.0.join("doomed");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for i in 0..40 {
        let sub = if i % 2 == 0 { "" } else { "sub" };
        std::fs::write(dir.join(sub).join(format!("f{i}.txt")), "x").unwrap();
    }

    let impact = impact_of("rm -rf doomed", &f.dir.0);

    assert_eq!((impact.count, impact.files.len()), (40, 40));
}
