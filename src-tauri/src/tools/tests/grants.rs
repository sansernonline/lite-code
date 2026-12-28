//! Grants from the screen (FR-FS-01, 02, 10, 11, 13) and what a restart keeps.
use super::*;
use crate::fs::{GrantStatus, GrantView};
use crate::tools::grants::{CreateGrant, UpdateGrant};
use crate::tools::messages;
use std::sync::Arc;

fn wanted(level: GrantLevel, expiry: GrantExpiry) -> CreateGrant {
    CreateGrant {
        workspace_id: None,
        level,
        expiry,
        conversation_id: None,
        local_only: false,
    }
}

impl Rig {
    /// A rig with no grant of its own.
    fn bare(name: &str) -> Self {
        let rig = Self::new(name);
        rig.tools.files.grants().clear();
        rig
    }

    /// Creates a grant over `folder`; returns it and how often the user was warned.
    fn grant(
        &self,
        mut wanted: CreateGrant,
        folder: &Path,
        says_yes: bool,
    ) -> (Result<String, String>, u32) {
        wanted
            .conversation_id
            .get_or_insert_with(|| self.chat.clone());
        let mut asked = 0;
        let folder = std::fs::canonicalize(folder).unwrap();
        let made = self.tools.grant_create(
            self.host(),
            wanted,
            || Ok(Some(folder.clone())),
            |_| {
                asked += 1;
                says_yes
            },
        );
        (made.map(|g| g.unwrap().id), asked)
    }

    fn update(&self, change: UpdateGrant, says_yes: bool) -> (Result<(), String>, u32) {
        let mut asked = 0;
        let made = self.tools.grant_update(self.host(), change, |_| {
            asked += 1;
            says_yes
        });
        (made.map(drop), asked)
    }

    fn grants(&self) -> Vec<GrantView> {
        let chat = Some(self.chat.as_str());
        self.tools.grant_list(self.host(), None, chat).unwrap()
    }

    fn reads(&self, path: &Path) -> bool {
        let outcome = self.call("g", Func::Read, json!({ "path": path }));
        // A refusal is a result too, so only the file's own text proves a read.
        matches!(outcome, Outcome::Done { result } if result.content.contains(BODY))
    }

    /// The same data, after the app was closed and opened again.
    fn restarted(mut self) -> Self {
        let checkpoints = self._checkpoints.0.clone();
        self.tools = Toolbox::new(Box::new(FakeBackend::default()), checkpoints);
        self.tools.restore_grants(&self.store.lock().unwrap());
        self
    }
}

const BODY: &str = "grant-body-7f3a";

#[test]
fn fr_fs_01_a_grant_covers_the_folder_the_native_box_returned() {
    let rig = Rig::bare("gcreate");
    let file = rig.file("a.txt", BODY);
    assert!(!rig.reads(&file));

    let (made, asked) = rig.grant(
        wanted(GrantLevel::ReadOnly, GrantExpiry::Conversation),
        &rig.ws.0,
        false,
    );

    made.unwrap();
    assert_eq!(asked, 0, "the default needs no second question");
    assert!(rig.reads(&file));
    assert!(rig
        .audit()
        .contains(&("grant_change".into(), "create".into())));
}

#[test]
fn fr_fs_01_a_closed_box_grants_nothing_and_the_web_view_sends_no_path() {
    let rig = Rig::bare("gcancel");
    let request = wanted(GrantLevel::RwAsk, GrantExpiry::UntilRevoked);

    let made = rig
        .tools
        .grant_create(rig.host(), request, || Ok(None), |_| true);

    assert_eq!(made.unwrap(), None);
    assert!(rig.grants().is_empty());
    let sent = json!({ "level": "rw_ask", "expiry": "1h", "path": "C:\\" });
    assert!(serde_json::from_value::<CreateGrant>(sent).is_err());
}

#[test]
fn fr_fs_02_a_wider_grant_is_confirmed_and_a_refusal_grants_nothing() {
    let rig = Rig::bare("gwide");

    let (refused, asked) = rig.grant(
        wanted(GrantLevel::RwAsk, GrantExpiry::UntilRevoked),
        &rig.ws.0,
        false,
    );

    assert_eq!(refused, Err(messages::GRANT_NOT_CONFIRMED.into()));
    assert_eq!((asked, rig.grants().len()), (1, 0));
    assert!(rig
        .audit()
        .contains(&("grant_change".into(), "widen".into())));
}

#[test]
fn fr_fs_02_widening_asks_and_narrowing_does_not() {
    let rig = Rig::bare("gupdate");
    let id = rig
        .grant(
            wanted(GrantLevel::RwAsk, GrantExpiry::OneHour),
            &rig.ws.0,
            true,
        )
        .0
        .unwrap();
    let change = |level, expiry, local_only| UpdateGrant {
        grant_id: id.clone(),
        level,
        expiry,
        conversation_id: None,
        local_only,
    };
    let narrower = [
        change(Some(GrantLevel::ReadOnly), None, None),
        change(None, None, Some(true)),
    ];
    let wider = [
        change(Some(GrantLevel::RwAsk), None, None),
        change(None, Some(GrantExpiry::UntilRevoked), None),
        change(None, Some(GrantExpiry::OneHour), None),
        change(None, None, Some(false)),
    ];

    for c in narrower {
        assert_eq!(rig.update(c, false), (Ok(()), 0));
    }
    for c in wider {
        let kept = rig.grants()[0].grant.clone();
        let (refused, asked) = rig.update(c.clone(), false);
        assert_eq!((refused.is_err(), asked), (true, 1), "{c:?}");
        assert_eq!(rig.grants()[0].grant, kept, "{c:?}");
    }
    let (made, asked) = rig.update(change(Some(GrantLevel::RwNoask), None, None), true);
    assert_eq!((made, asked), (Ok(()), 1));
    assert_eq!(rig.grants()[0].grant.level, GrantLevel::RwNoask);
}

#[test]
fn fr_fs_10_revoking_asks_nothing_and_holds_at_once_and_after_a_restart() {
    let rig = Rig::bare("grevoke");
    let file = rig.file("a.txt", BODY);
    let id = rig
        .grant(
            wanted(GrantLevel::ReadOnly, GrantExpiry::UntilRevoked),
            &rig.ws.0,
            true,
        )
        .0
        .unwrap();
    assert!(rig.reads(&file));

    assert_eq!(rig.tools.grant_revoke(rig.host(), &id), Ok(true));

    assert!(!rig.reads(&file));
    assert_eq!(rig.grants()[0].status, GrantStatus::Revoked);
    let rig = rig.restarted();
    assert!(!rig.reads(&file));
    assert_eq!(rig.grants()[0].status, GrantStatus::Revoked);
}

#[test]
fn fr_fs_02_a_restart_brings_back_only_what_still_holds() {
    let rig = Rig::bare("grestart");
    let folders = ["kept", "chat", "expired"].map(|n| {
        let folder = rig.ws.0.join(n);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), BODY).unwrap();
        folder
    });
    let [kept, chat, expired] = &folders;
    let until = wanted(GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);
    rig.grant(until, kept, true).0.unwrap();
    let in_chat = wanted(GrantLevel::ReadOnly, GrantExpiry::Conversation);
    rig.grant(in_chat, chat, true).0.unwrap();
    rig.grant(
        wanted(GrantLevel::ReadOnly, GrantExpiry::OneHour),
        expired,
        true,
    )
    .0
    .unwrap();
    rig.store
        .lock()
        .unwrap()
        .conn()
        .execute(
            "UPDATE grants SET expires_at = 1 WHERE expiry_kind = 'one_hour'",
            [],
        )
        .unwrap();

    let rig = rig.restarted();

    let reads = [kept, chat, expired].map(|f| rig.reads(&f.join("a.txt")));
    assert_eq!(reads, [true, false, false]);
}

#[test]
fn fr_fs_01_a_protected_folder_is_refused() {
    let rig = Rig::bare("gprotected");
    let git = rig.ws.0.join(".git");
    std::fs::create_dir(&git).unwrap();

    let (made, asked) = rig.grant(
        wanted(GrantLevel::ReadOnly, GrantExpiry::UntilRevoked),
        &git,
        true,
    );

    assert_eq!(made, Err(crate::fs::messages::PROTECTED_GRANT.into()));
    assert_eq!(asked, 0);
}

#[test]
fn fr_fs_17_a_grant_serves_only_the_chats_of_its_workspace() {
    let rig = Rig::bare("gworkspace");
    let file = rig.file("a.txt", BODY);
    rig.grant(
        wanted(GrantLevel::ReadOnly, GrantExpiry::UntilRevoked),
        &rig.ws.0,
        true,
    )
    .0
    .unwrap();
    let other = {
        let store = rig.store.lock().unwrap();
        let workspace = store.create_workspace("other").unwrap();
        store.create_conversation(&workspace, "two").unwrap()
    };

    let outcome = rig.call_in(&other, "g", Func::Read, json!({ "path": file }));

    assert!(
        !matches!(&outcome, Outcome::Done { result } if result.content.contains(BODY)),
        "{outcome:?}"
    );
}

/// D151: the history the model is sent again still holds what was read before the restart.
#[test]
fn d151_a_chat_with_stored_tool_results_is_tainted_from_its_first_call() {
    let rig = Rig::new("history");
    rig.rule(Rule::Command("git status *".into()), true)
        .unwrap();
    let line = shell("git status --short -- x");
    let clean = rig.call("r0", Func::Shell, shell("git status -- x"));
    assert!(!is_question(&clean), "{clean:?}");
    rig.store
        .lock()
        .unwrap()
        .append_message(&crate::store::NewMessage {
            conversation_id: &rig.chat,
            parent_id: None,
            role: "tool",
            origin: "web_content",
            content_json: "[]",
        })
        .unwrap();

    let rig = rig.restarted_keeping_rules();

    assert!(is_question(&rig.call("r1", Func::Shell, line)));
}

impl Rig {
    fn restarted_keeping_rules(mut self) -> Self {
        let checkpoints = self._checkpoints.0.clone();
        self.tools = Toolbox::new(Box::new(FakeBackend::default()), checkpoints);
        let grant = NewGrant {
            path: &self.ws.0,
            level: GrantLevel::RwAsk,
            expiry: GrantExpiry::UntilRevoked,
            conversation_id: None,
            local_only: false,
        };
        self.tools.files.grants().create(grant, 0).unwrap();
        self
    }
}

/// A junction on Windows (no admin needed), a symlink elsewhere.
fn link(at: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(at)
            .arg(target)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
}

fn folder(rig: &Rig, name: &str) -> PathBuf {
    let path = rig.ws.0.join(name);
    std::fs::create_dir(&path).unwrap();
    path
}

impl Rig {
    /// Every warning a grant of `picked` shows, answered No.
    fn warnings(&self, picked: &Path) -> Vec<String> {
        let mut wanted = wanted(GrantLevel::ReadOnly, GrantExpiry::Conversation);
        wanted.conversation_id = Some(self.chat.clone());
        let mut shown = Vec::new();
        let _ = self.tools.grant_create(
            self.host(),
            wanted,
            || Ok(Some(picked.to_path_buf())),
            |text| {
                shown.push(text.to_string());
                false
            },
        );
        shown
    }

    fn grant_rows(&self) -> Vec<(String, String, String)> {
        let rows = self.store.lock().unwrap().audit_events().unwrap();
        rows.into_iter()
            .filter(|r| r.category == "grant_change")
            .map(|r| (r.action, r.result, r.details_json.unwrap_or_default()))
            .collect()
    }
}

#[test]
fn fr_fs_01_s27_a_granted_folder_swapped_for_a_link_is_not_written_or_started_in() {
    let rig = Rig::bare("gswap");
    let (sub, outside) = (folder(&rig, "sub"), folder(&rig, "outside"));
    let kept = wanted(GrantLevel::RwAsk, GrantExpiry::UntilRevoked);
    rig.grant(kept, &sub, true).0.unwrap();
    assert_eq!(rig.tools.writable(rig.host(), &rig.chat).len(), 1);

    std::fs::remove_dir(&sub).unwrap();
    link(&sub, &outside);

    assert_eq!(
        rig.tools.writable(rig.host(), &rig.chat),
        Vec::<PathBuf>::new()
    );
    assert_eq!(rig.tools.default_folder(rig.host(), &rig.chat), None);
    let rig = rig.restarted();
    assert!(rig.tools.files.grants().list(0).is_empty());
}

#[test]
fn fr_fs_01_s29_the_warning_names_the_real_folder_of_a_link_a_drive_and_home() {
    let rig = Rig::bare("gpick");
    let target = folder(&rig, "target");
    let assets = rig.ws.0.join("assets");
    link(&assets, &target);
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let drive = rig.ws.0.ancestors().last().unwrap().to_path_buf();

    let shown = rig.warnings(&assets);
    assert_eq!(shown.len(), 1);
    let real = std::fs::canonicalize(&target).unwrap();
    assert!(shown[0].contains(&crate::fs::plain(&real)), "{}", shown[0]);
    assert!(
        shown[0].contains(&assets.display().to_string()),
        "{}",
        shown[0]
    );
    let home = PathBuf::from(home.unwrap());
    let all_users = home.parent().unwrap().to_path_buf();
    for picked in [drive, home, all_users] {
        assert_eq!(rig.warnings(&picked).len(), 1, "{}", picked.display());
    }
    assert_eq!(rig.warnings(&real).len(), 0);
    assert_eq!(rig.grants().len(), 1);
}

#[test]
fn fr_fs_11_s30_the_record_of_a_grant_says_what_changed_from_what() {
    let rig = Rig::bare("gaudit");
    let id = rig
        .grant(
            wanted(GrantLevel::ReadOnly, GrantExpiry::UntilRevoked),
            &rig.ws.0,
            true,
        )
        .0
        .unwrap();
    let change = UpdateGrant {
        grant_id: id.clone(),
        level: Some(GrantLevel::RwNoask),
        ..UpdateGrant::default()
    };
    rig.update(change, true).0.unwrap();
    let workspace = rig.grants()[0].grant.workspace_id.clone().unwrap();

    rig.tools.grant_revoke(rig.host(), &id).unwrap();
    assert_eq!(rig.tools.grant_revoke(rig.host(), "no-such-id"), Ok(false));

    let rows = rig.grant_rows();
    let actions: Vec<_> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(actions, ["widen", "widen", "revoke"]);
    let details: Value = serde_json::from_str(&rows[1].2).unwrap();
    assert_eq!(details["workspaceId"], json!(workspace));
    assert_eq!(details["before"]["level"], "read_only");
    assert_eq!(details["after"]["level"], "rw_noask");
    assert_eq!(details["after"]["expiryKind"], "until_revoked");
    assert_eq!(details["after"]["localOnly"], false);
    let revoked: Value = serde_json::from_str(&rows[2].2).unwrap();
    assert_eq!(revoked["before"]["level"], "rw_noask");
}

/// S31: a revoke that arrives while a change is being written waits for it, then wins.
#[test]
fn fr_fs_10_s31_a_revoke_during_an_update_is_not_undone() {
    let rig = Rig::bare("grace");
    let id = rig
        .grant(
            wanted(GrantLevel::RwAsk, GrantExpiry::UntilRevoked),
            &rig.ws.0,
            true,
        )
        .0
        .unwrap();
    let narrow = UpdateGrant {
        grant_id: id.clone(),
        level: Some(GrantLevel::ReadOnly),
        ..UpdateGrant::default()
    };
    let pause = || std::thread::sleep(std::time::Duration::from_millis(200));

    std::thread::scope(|threads| {
        // Holds the update between its last check and its write.
        let database = rig.store.lock().unwrap();
        let updating = threads.spawn(|| rig.update(narrow, true));
        pause();
        let revoking = threads.spawn(|| rig.tools.grant_revoke(rig.host(), &id));
        pause();
        drop(database);
        updating.join().unwrap().0.unwrap();
        assert_eq!(revoking.join().unwrap(), Ok(true));
    });

    assert_eq!(rig.grants()[0].status, GrantStatus::Revoked);
}

#[test]
fn fr_fs_10_s31_a_grant_changed_while_the_box_was_open_is_not_overwritten() {
    let rig = Rig::bare("gstale");
    let id = rig
        .grant(
            wanted(GrantLevel::RwAsk, GrantExpiry::UntilRevoked),
            &rig.ws.0,
            true,
        )
        .0
        .unwrap();
    let change = |level| UpdateGrant {
        grant_id: id.clone(),
        level: Some(level),
        ..UpdateGrant::default()
    };

    // Narrowing while the question is open also proves no lock is held over it.
    let widened = rig
        .tools
        .grant_update(rig.host(), change(GrantLevel::RwNoask), |_| {
            rig.update(change(GrantLevel::ReadOnly), false).0.unwrap();
            true
        });

    assert!(widened.is_err());
    assert_eq!(rig.grants()[0].grant.level, GrantLevel::ReadOnly);
}

#[test]
fn fr_fs_11_revoked_and_expired_grants_are_still_listed_after_a_restart() {
    let rig = Rig::bare("glisted");
    let ids = ["revoked", "expired", "chat"].map(|name| {
        let expiry = match name {
            "expired" => GrantExpiry::OneHour,
            "chat" => GrantExpiry::Conversation,
            _ => GrantExpiry::UntilRevoked,
        };
        let path = folder(&rig, name);
        rig.grant(wanted(GrantLevel::ReadOnly, expiry), &path, true)
            .0
            .unwrap()
    });
    rig.tools.grant_revoke(rig.host(), &ids[0]).unwrap();
    rig.store
        .lock()
        .unwrap()
        .conn()
        .execute(
            "UPDATE grants SET expires_at = 1 WHERE expiry_kind = 'one_hour'",
            [],
        )
        .unwrap();

    let rig = rig.restarted();

    let listed = rig.grants();
    let status = |id: &str| listed.iter().find(|v| v.grant.id == id).map(|v| v.status);
    assert_eq!(listed.len(), 3);
    assert_eq!(status(&ids[0]), Some(GrantStatus::Revoked));
    assert_eq!(status(&ids[1]), Some(GrantStatus::Expired));
    assert_eq!(status(&ids[2]), Some(GrantStatus::Expired));
}

#[test]
fn fr_fs_02_a_grant_of_one_chat_does_not_replace_another_chats_in_silence() {
    let rig = Rig::bare("greplace");
    let other = {
        let store = rig.store.lock().unwrap();
        let workspace = store.conversation_workspace(&rig.chat).unwrap().unwrap();
        store.create_conversation(&workspace, "two").unwrap()
    };
    let in_chat = |chat: &str| {
        let mut wanted = wanted(GrantLevel::ReadOnly, GrantExpiry::Conversation);
        wanted.conversation_id = Some(chat.into());
        wanted
    };

    // Over one that serves every chat: a narrower one for one chat takes it from the rest.
    let all = wanted(GrantLevel::ReadOnly, GrantExpiry::UntilRevoked);
    rig.grant(all, &rig.ws.0, true).0.unwrap();
    let (refused, asked) = rig.grant(in_chat(&other), &rig.ws.0, false);
    assert_eq!((refused.is_err(), asked), (true, 1));

    let mut shown = String::new();
    let _ = rig.tools.grant_create(
        rig.host(),
        in_chat(&rig.chat),
        || Ok(Some(rig.ws.0.clone())),
        |text| {
            shown = text.into();
            false
        },
    );
    assert!(shown.contains("แทนสิทธิ์เดิม"), "{shown}");
}

#[test]
fn fr_fs_10_r12_a_grant_that_is_revoked_replaced_or_expires_tells_the_screen() {
    let mut rig = Rig::bare("gevents");
    let heard = Arc::new(Mutex::new(Vec::new()));
    let listen = |tools: &Toolbox| {
        let heard = Arc::clone(&heard);
        tools.on_events(Arc::new(move |event: &str, payload: Value| {
            assert_eq!(event, "grant:expired");
            let id = payload["grantId"].as_str().unwrap().to_string();
            heard.lock().unwrap().push(id);
        }));
    };
    listen(&rig.tools);
    let kept = |level| wanted(level, GrantExpiry::OneHour);
    let first = rig.grant(kept(GrantLevel::ReadOnly), &rig.ws.0, true);
    let first = first.0.unwrap();
    let second = rig.grant(kept(GrantLevel::RwAsk), &rig.ws.0, true);
    let second = second.0.unwrap();
    assert_eq!(*heard.lock().unwrap(), std::slice::from_ref(&first));
    rig.tools.grant_revoke(rig.host(), &second).unwrap();
    assert_eq!(*heard.lock().unwrap(), [first, second]);

    let third = rig.grant(kept(GrantLevel::ReadOnly), &rig.ws.0, true);
    let third = third.0.unwrap();
    heard.lock().unwrap().clear();
    let soon = crate::tools::engine::now_ms() + 300;
    rig.store
        .lock()
        .unwrap()
        .conn()
        .execute(
            "UPDATE grants SET expires_at = ?1 WHERE revoked_at IS NULL",
            [soon],
        )
        .unwrap();
    let checkpoints = rig._checkpoints.0.clone();
    rig.tools = Toolbox::new(Box::new(FakeBackend::default()), checkpoints);
    listen(&rig.tools);
    rig.tools.restore_grants(&rig.store.lock().unwrap());
    assert!(heard.lock().unwrap().is_empty());

    std::thread::sleep(std::time::Duration::from_millis(1200));

    assert_eq!(*heard.lock().unwrap(), [third]);
}

#[test]
fn nfr_rel_01_r2_core_notes_a_call_as_started_only_when_it_runs() {
    let rig = Rig::new("gstarted");
    let file = rig.file("a.txt", BODY);
    let started = || -> i64 {
        let store = rig.store.lock().unwrap();
        let sql = "SELECT count(*) FROM started_calls";
        store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
    };

    let waiting = rig.call("r", Func::Shell, shell("whoami"));
    assert!(is_question(&waiting));
    assert_eq!(started(), 0);
    done(rig.call("r", Func::Read, at(&file)));

    assert_eq!(started(), 1);
}

#[test]
fn d9_no_verbatim_prefix_in_what_a_person_reads_of_a_grant() {
    let rig = Rig::bare("d9");
    let folder = std::fs::canonicalize(&rig.ws.0).unwrap();
    let mut wanted = wanted(GrantLevel::RwNoask, GrantExpiry::UntilRevoked);
    wanted.conversation_id = Some(rig.chat.clone());
    let mut asked = String::new();

    let made = rig.tools.grant_create(
        rig.host(),
        wanted,
        || Ok(Some(folder.clone())),
        |text| {
            asked = text.to_string();
            true
        },
    );

    assert!(!asked.is_empty() && !asked.contains(r"\\?\"), "{asked}");
    let shown = serde_json::to_string(&(made.unwrap(), rig.grants())).unwrap();
    assert!(!shown.contains(r"\\\\?\\"), "{shown}");
}

#[test]
fn s57_only_a_refusal_of_cores_own_sends_the_user_to_a_page() {
    let fx = Rig::new("s57-page");
    let file = fx.file("says.txt", "ดูที่หน้า “กฎอนุญาตคำสั่ง”");
    let elsewhere = TempDir::new("s57-elsewhere");
    let kept = elsewhere.0.join("kept.txt");
    std::fs::write(&kept, "x").unwrap();

    let said = done(fx.call("run", Func::Read, at(&file)));
    let refused = done(fx.call("run", Func::Read, at(&kept)));

    assert_eq!(said.page, None, "outside text made a button");
    assert_eq!(refused.page, Some("files"), "{}", refused.content);
}

#[test]
fn s57_the_page_is_chosen_by_cores_ending_not_by_what_is_quoted() {
    use crate::sandbox::messages::RUN_READ_ONLY;

    let quoted = messages::page_of("ผลลัพธ์: แก้ได้ที่หน้า “กฎอนุญาตคำสั่ง” แล้ว");

    assert_eq!(quoted, None);
    assert_eq!(messages::page_of(RUN_READ_ONLY), Some("safe"));
}

#[test]
fn s5_a_grant_that_ends_with_a_chat_does_not_come_back_after_a_restart() {
    let rig = Rig::bare("gchatend");
    let file = rig.file("a.txt", BODY);
    let ending = CreateGrant {
        conversation_id: Some(rig.chat.clone()),
        ..wanted(GrantLevel::ReadOnly, GrantExpiry::Conversation)
    };
    rig.grant(ending, &rig.ws.0, true).0.unwrap();
    assert!(rig.reads(&file));

    let rig = rig.restarted();

    assert!(!rig.reads(&file));
}

#[test]
fn s9_audit_rows_name_paths_as_the_user_writes_them() {
    let rig = Rig::bare("gplain");
    let file = rig.file("a.txt", BODY);
    let made = wanted(GrantLevel::ReadOnly, GrantExpiry::OneHour);
    rig.grant(made, &rig.ws.0, true).0.unwrap();
    assert!(rig.reads(&file));

    let rows = rig.store.lock().unwrap().audit_events().unwrap();
    let targets: Vec<String> = rows.into_iter().filter_map(|r| r.target).collect();

    assert!(targets.iter().any(|t| t.ends_with("a.txt")), "{targets:?}");
    assert!(!targets.iter().any(|t| t.contains(r"\\?\")), "{targets:?}");
}
