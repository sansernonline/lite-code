use crate::policy::CautionLevel::{self, AllowListed, AskAlways, Balanced};
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::{
    ConnectionRow, ImportMode, NewQueued, QueueSent, Store, StoreError, TurnStarted,
};

const CONN: &str = "0198a000-0000-7000-8000-000000000001";
const SECRET_WORDS: &str = "ข้อความลับในคิว";

struct Chat {
    store: Store,
    id: String,
    secrets: MemoryStore,
    dir: TempDir,
}

fn chat(name: &str) -> Chat {
    let (dir, secrets) = (TempDir::new(name), MemoryStore::default());
    let store = Store::open(&dir.db(), &secrets).unwrap();
    store
        .insert_connection(&ConnectionRow {
            id: CONN.into(),
            name: "mine".into(),
            dialect: "openai_compat".into(),
            base_url: "https://api.openai.com/v1".into(),
            preset_id: Some("openai".into()),
            data_route: "direct".into(),
            status: "unreachable".into(),
            status_checked_at: None,
        })
        .unwrap();
    store.confirm_connection(CONN, "ready").unwrap();
    let id = store.new_conversation("t").unwrap();
    Chat {
        store,
        id,
        secrets,
        dir,
    }
}

fn item(chat: &str, text: &str) -> NewQueued {
    NewQueued {
        conversation_id: chat.into(),
        text: text.into(),
        model_choice_id: format!("{CONN}\ngpt"),
        model_label: "gpt".into(),
        is_local: false,
        mode: "chat".into(),
        permission: "ask".into(),
        is_raw: false,
    }
}

impl Chat {
    fn add(&self, text: &str) -> String {
        self.store
            .queue_add(&item(&self.id, text), Balanced)
            .unwrap()
    }

    fn run(&self) -> TurnStarted {
        let question = r#"[{"type":"text","text":"ข้อ A"}]"#;
        self.store.start_turn(&self.id, question).unwrap()
    }

    fn end(&self, turn: &TurnStarted, status: &str) {
        let answer = r#"[{"type":"text","text":"ตอบ"}]"#;
        self.store
            .save_answer(&turn.turn_id, answer, status, "gpt")
            .unwrap();
    }

    fn send(&self, id: &str, caution: CautionLevel) -> Result<QueueSent, StoreError> {
        self.store.queue_send(id, caution)
    }

    fn texts(&self) -> Vec<String> {
        let queue = self.store.queue(&self.id).unwrap();
        queue.items.into_iter().map(|i| i.text).collect()
    }

    fn held(&self) -> Option<String> {
        self.store.queue(&self.id).unwrap().pause_reason
    }

    fn asked(&self) -> Vec<String> {
        let rows = self.store.chat_messages(&self.id).unwrap();
        let users = rows.into_iter().filter(|m| m.role == "user");
        users.map(|m| m.content_json).collect()
    }

    fn count(&self, table: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM {table}");
        self.store.conn().query_row(&sql, [], |r| r.get(0)).unwrap()
    }
}

#[test]
fn tc_queue_003_nothing_empty_joins_and_the_running_turn_is_untouched() {
    let c = chat("q-empty");
    let turn = c.run();

    let refused = c.store.queue_add(&item(&c.id, "  \n "), Balanced);
    c.add("ข้อ B");

    assert_eq!(refused, Err(StoreError::InvalidRecord));
    assert_eq!(c.texts(), ["ข้อ B"]);
    assert_eq!(c.asked().len(), 1);
    c.end(&turn, "complete");
}

#[test]
fn tc_queue_004_the_first_item_goes_once_in_the_write_that_begins_its_turn() {
    let c = chat("q-fifo");
    let turn = c.run();
    let (b, later) = (c.add("ข้อ B"), c.add("ข้อ C"));
    assert_eq!(c.send(&b, Balanced).err(), Some(StoreError::QueueHeld));
    c.end(&turn, "complete");
    assert_eq!(c.send(&later, Balanced).err(), Some(StoreError::QueueHeld));

    let sent = c.send(&b, Balanced).unwrap();

    let queue = c.store.queue(&c.id).unwrap();
    assert_eq!(queue.items[0].status, "sending");
    assert_eq!(c.asked().len(), 2);
    assert_eq!(
        c.send(&b, Balanced).err(),
        Some(StoreError::QueueItemLocked)
    );
    c.end(&sent.turn, "complete");
    assert_eq!(c.texts(), ["ข้อ C"]);
    assert_eq!(c.held(), None);
}

#[test]
fn tc_queue_005_an_item_keeps_its_terms_and_never_goes_under_looser_ones() {
    let c = chat("q-terms");
    let id = c.store.queue_add(&item(&c.id, "x"), Balanced).unwrap();
    let kept = &c.store.queue(&c.id).unwrap().items[0];
    assert_eq!(
        (kept.model_label.as_str(), kept.caution_level.as_str()),
        ("gpt", "balanced")
    );
    assert_eq!(
        (kept.mode.as_str(), kept.permission.as_str()),
        ("chat", "ask")
    );

    let looser = c.send(&id, AllowListed).err();

    assert_eq!(looser, Some(StoreError::QueueHeld));
    assert_eq!(c.held().as_deref(), Some("permission_changed"));
    assert!(c.asked().is_empty());
    c.store.queue_resume(&c.id).unwrap();
    assert!(
        c.send(&id, AskAlways).is_ok(),
        "a stricter level still sends"
    );
}

#[test]
fn tc_queue_005_the_screen_cannot_queue_a_looser_permission_or_a_loop() {
    let c = chat("q-loose");

    let auto = NewQueued {
        permission: "auto".into(),
        ..item(&c.id, "x")
    };
    let looped = NewQueued {
        mode: "loop".into(),
        ..item(&c.id, "x")
    };

    assert!(c.store.queue_add(&auto, Balanced).is_err());
    assert!(c.store.queue_add(&looped, Balanced).is_err());
    assert!(c.texts().is_empty());
}

#[test]
fn tc_queue_007_edit_remove_and_reorder_decide_what_goes() {
    let c = chat("q-edit");
    let turn = c.run();
    let (b, x, d) = (c.add("ข้อ B"), c.add("ข้อ C"), c.add("ข้อ D"));

    c.store.queue_update(&b, "ข้อ B ใหม่", 1).unwrap();
    c.store.queue_remove(&x).unwrap();
    c.store
        .queue_reorder(&c.id, &[d.clone(), b.clone()])
        .unwrap();

    assert_eq!(c.texts(), ["ข้อ D", "ข้อ B ใหม่"]);
    assert_eq!(
        c.store.queue_update(&b, "ทับ", 1),
        Err(StoreError::InvalidRecord),
        "an old revision"
    );
    assert!(c
        .store
        .queue_reorder(&c.id, std::slice::from_ref(&d))
        .is_err());
    c.end(&turn, "complete");
    assert!(c.send(&d, Balanced).is_ok());
}

#[test]
fn tc_queue_009_an_item_being_sent_cannot_be_changed() {
    let c = chat("q-locked");
    let (b, x) = (c.add("ข้อ B"), c.add("ข้อ C"));
    c.send(&b, Balanced).unwrap();

    let locked = Err(StoreError::QueueItemLocked);
    assert_eq!(c.store.queue_update(&b, "ใหม่", 1), locked);
    assert_eq!(c.store.queue_remove(&b), locked);
    assert_eq!(c.store.queue_reorder(&c.id, &[x, b]), locked);
    assert_eq!(c.texts(), ["ข้อ B", "ข้อ C"]);
}

#[test]
fn tc_queue_010_022_a_failed_or_cut_turn_holds_the_queue_until_resumed() {
    for status in ["error", "partial"] {
        let c = chat("q-failed");
        let turn = c.run();
        let (b, _) = (c.add("ข้อ B"), c.add("ข้อ C"));

        c.end(&turn, status);

        assert_eq!(c.held().as_deref(), Some("turn_failed"), "{status}");
        assert_eq!(c.send(&b, Balanced).err(), Some(StoreError::QueueHeld));
        assert_eq!(c.texts().len(), 2);
        c.store.queue_resume(&c.id).unwrap();
        assert!(c.send(&b, Balanced).is_ok());
    }
}

#[test]
fn tc_queue_022_what_joins_just_after_a_failed_turn_is_held_too() {
    let c = chat("q-late");
    let turn = c.run();
    c.end(&turn, "error");

    let b = c.add("ข้อ B");

    assert_eq!(c.held().as_deref(), Some("turn_failed"));
    assert_eq!(c.send(&b, Balanced).err(), Some(StoreError::QueueHeld));
}

#[test]
fn tc_queue_011_the_stop_button_and_the_emergency_stop_hold_the_queue() {
    let c = chat("q-stop");
    let turn = c.run();
    c.add("ข้อ B");

    c.store.queue_pause(&c.id, "user_stopped").unwrap();
    c.end(&turn, "partial");
    assert_eq!(c.held().as_deref(), Some("user_stopped"));

    let store = std::sync::Mutex::new(c.store);
    let runner = crate::proc::Runner::new(crate::proc::RateLimits::default());
    let providers = crate::providers::Providers::default();
    crate::proc::command::stop_everything(None, &runner, &providers, Some(&store), |_, _| {})
        .unwrap();
    let queue = store.lock().unwrap().queue(&c.id).unwrap();
    assert_eq!(queue.pause_reason.as_deref(), Some("emergency_stop"));
    assert_eq!(queue.items.len(), 1);
}

#[test]
fn tc_queue_012_an_item_whose_connection_is_gone_is_held_not_sent_elsewhere() {
    let c = chat("q-route");
    let b = c.add("ข้อ B");
    c.store
        .conn()
        .execute("DELETE FROM connections WHERE id = ?1", [CONN])
        .unwrap();

    assert_eq!(c.send(&b, Balanced).err(), Some(StoreError::QueueHeld));

    assert_eq!(c.held().as_deref(), Some("route_unavailable"));
    assert!(c.asked().is_empty());
}

#[test]
fn tc_queue_013_after_a_restart_the_queue_is_kept_and_held() {
    let c = chat("q-restart");
    c.add("ข้อ B");
    c.add("ข้อ C");
    let Chat {
        store,
        id,
        secrets,
        dir,
    } = c;
    drop(store);

    let store = Store::open(&dir.db(), &secrets).unwrap();
    store.recover_interrupted().unwrap();

    let queue = store.queue(&id).unwrap();
    assert_eq!(queue.pause_reason.as_deref(), Some("app_restarted"));
    assert_eq!(queue.items.len(), 2);
}

#[test]
fn tc_queue_013_a_crash_after_sending_began_neither_repeats_nor_hides_the_item() {
    let c = chat("q-crash");
    let b = c.add("ข้อ B");
    c.send(&b, Balanced).unwrap();
    let Chat {
        store,
        id,
        secrets,
        dir,
    } = c;
    drop(store);

    let store = Store::open(&dir.db(), &secrets).unwrap();
    store.recover_interrupted().unwrap();

    let queue = store.queue(&id).unwrap();
    assert_eq!(queue.pause_reason.as_deref(), Some("send_interrupted"));
    assert!(queue.items.is_empty());
    let rows = store.chat_messages(&id).unwrap();
    assert_eq!(
        rows.iter()
            .filter(|m| m.content_json.contains("ข้อ B"))
            .count(),
        1
    );
    assert_eq!(
        store.queue_send(&b, Balanced).err(),
        Some(StoreError::InvalidRecord)
    );
}

#[test]
fn tc_queue_018_the_twenty_first_item_is_refused_in_core() {
    let c = chat("q-full");
    let first = c.add("0");
    for n in 1..20 {
        c.add(&n.to_string());
    }

    let full = c.store.queue_add(&item(&c.id, "21"), Balanced);
    c.store.queue_remove(&first).unwrap();
    let again = c.store.queue_add(&item(&c.id, "21"), Balanced);

    assert_eq!(full.unwrap_err().code(), "queue_full");
    assert!(again.is_ok());
    assert_eq!(c.texts().len(), 20);
}

#[test]
fn fr_queue_01_too_long_a_text_is_refused_and_no_error_quotes_it() {
    let c = chat("q-long");
    let long = SECRET_WORDS.repeat(10_000);

    let refused = c
        .store
        .queue_add(&item(&c.id, &long), Balanced)
        .unwrap_err();

    assert_eq!(refused.code(), "queue_text_too_long");
    assert!(!format!("{refused} {refused:?}").contains("ลับ"));
}

#[test]
fn fr_queue_05_deleting_a_chat_or_everything_takes_its_queue() {
    for sql in ["DELETE FROM conversations", "DELETE FROM workspaces"] {
        let c = chat("q-delete");
        c.add(SECRET_WORDS);
        c.store.queue_pause(&c.id, "user").unwrap();

        c.store.conn().execute(sql, []).unwrap();

        assert_eq!((c.count("prompt_queue"), c.count("queue_state")), (0, 0));
    }
}

#[test]
fn fr_queue_05_a_queue_travels_in_the_export_and_arrives_held() {
    let c = chat("q-export");
    c.add("ข้อ B");
    let b = c.store.queue(&c.id).unwrap().items[0].item_id.clone();
    c.send(&b, Balanced).unwrap();
    let raw = NewQueued {
        is_raw: true,
        ..item(&c.id, "ข้อ C")
    };
    c.store.queue_add(&raw, Balanced).unwrap();
    let file = c.dir.0.join("all.lca");
    c.store.export_archive(&file).unwrap();

    let there = chat("q-import");
    there
        .store
        .import_archive(&file, ImportMode::Merge, &[])
        .unwrap();

    let queue = there.store.queue(&c.id).unwrap();
    assert_eq!(queue.pause_reason.as_deref(), Some("imported"));
    assert_eq!(queue.items.len(), 1);
    assert_eq!(queue.items[0].text, "ข้อ C");
    assert!(queue.items[0].is_raw);
}

#[test]
fn tc_queue_011_stopping_the_round_of_the_last_item_holds_nothing() {
    let c = chat("q-last-stop");
    let b = c.add("ข้อ B");
    let sent = c.send(&b, Balanced).unwrap();

    c.store.queue_pause(&c.id, "user_stopped").unwrap();
    c.store.queue_hold_all().unwrap();
    c.end(&sent.turn, "error");

    assert_eq!(c.held(), None);
}

#[test]
fn tc_queue_018_the_item_being_sent_counts_against_the_limit() {
    let c = chat("q-full-sending");
    let first = c.add("0");
    for n in 1..20 {
        c.add(&n.to_string());
    }
    c.send(&first, Balanced).unwrap();

    let full = c.store.queue_add(&item(&c.id, "21"), Balanced);

    assert_eq!(full.unwrap_err().code(), "queue_full");
    assert_eq!(c.texts().len(), 20);
}

#[test]
fn fr_queue_07_tc_queue_019_the_counts_of_every_chat_with_waiting_items() {
    let c = chat("q-counts");
    assert!(c.store.queue_counts().unwrap().is_empty());
    let other = c.store.new_conversation("u").unwrap();
    let quiet = c.store.new_conversation("v").unwrap();
    let first = c.add("ข้อ B");
    c.add("ข้อ C");
    let removed = c
        .store
        .queue_add(&item(&other, SECRET_WORDS), Balanced)
        .unwrap();
    c.store.queue_add(&item(&other, "ข้อ E"), Balanced).unwrap();
    c.store.queue_add(&item(&quiet, "ข้อ F"), Balanced).unwrap();
    c.store.queue_remove(&removed).unwrap();
    c.store.queue_pause(&other, "user").unwrap();
    c.send(&first, Balanced).unwrap();
    c.store
        .conn()
        .execute("DELETE FROM conversations WHERE id = ?1", [&quiet])
        .unwrap();

    let counts = c.store.queue_counts().unwrap();

    let mut found: Vec<_> = counts
        .iter()
        .map(|q| {
            (
                q.conversation_id.clone(),
                q.title.clone(),
                q.waiting,
                q.paused,
            )
        })
        .collect();
    found.sort();
    let mut wanted = vec![
        (c.id.clone(), "t".into(), 1, false),
        (other, "u".into(), 1, true),
    ];
    wanted.sort();
    assert_eq!(found, wanted);
    assert!(!serde_json::to_string(&counts).unwrap().contains("ข้อ"));
}
