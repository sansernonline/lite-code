use super::super::tests::{asked, endpoint, sent_user, Fake, Rig, CHAT};
use super::*;
use crate::memory::command::for_turn;
use crate::providers::tests::Server;
use crate::store::{MemoryItem, Tier};

fn found(items: &[(&str, &str)]) -> String {
    let items: Vec<Value> = items
        .iter()
        .map(|(kind, text)| json!({ "type": kind, "text": text }))
        .collect();
    json!({ "items": items }).to_string()
}

/// What the model was last given to take notes from.
fn read_last(server: &Server) -> String {
    let requests = server.requests();
    let sent = requests.iter().rfind(|r| r.starts_with(CHAT)).unwrap();
    let text = &sent_user(sent)["trusted"]["user_message"];
    text.as_str().unwrap().to_owned()
}

impl Rig {
    fn finished(&self, text: &str) -> String {
        let turn = self.turn(text);
        self.answer(&turn);
        turn
    }

    fn answer(&self, turn_id: &str) {
        let answer = json!([{ "type": "text", "text": "ตอบ" }]).to_string();
        let store = self.store.lock().unwrap();
        store
            .save_answer(turn_id, &answer, "complete", "A")
            .unwrap();
    }

    /// What the app does with each turn before the model is asked.
    fn recall(&self, turn_id: &str) {
        for_turn(&self.store.lock().unwrap(), turn_id, true).unwrap();
    }

    /// One of the three switches that stop the notes.
    fn switch_notes(&self, name: &str, is_on: bool) {
        match name {
            "function" => self.set(json!({ "functions": { "memory": is_on } })),
            "app" => self.set(json!({ "enabled": is_on })),
            _ => {
                let store = self.store.lock().unwrap();
                let chat = &self.conversation;
                store.save_chat_brain_enabled(chat, Some(is_on)).unwrap();
                return;
            }
        }
        .unwrap();
    }

    fn note(&self, turn_id: &str) -> Noted {
        let noted = take_notes(&self.store, &self.secrets, &self.brain, turn_id);
        tauri::async_runtime::block_on(noted).unwrap()
    }

    fn memories(&self) -> Vec<MemoryItem> {
        let store = self.store.lock().unwrap();
        store.memories(Some(&self.conversation)).unwrap()
    }

    fn kept(&self) -> Vec<(Category, String)> {
        let items = self.memories().into_iter();
        items.map(|item| (item.category, item.text)).collect()
    }
}

#[test]
fn fr_mem_02_tc_mem_004_019_what_the_user_said_is_kept_for_the_chat_as_mini_brains() {
    let server = endpoint(&found(&[
        ("goal", "ช่วยสรุปรายงานนี้"),
        ("constraint", "เป็นภาษาไทย"),
    ]));
    let rig = Rig::new("mem-notes", &server.url);

    let noted = rig.note(&rig.finished("ช่วยสรุปรายงานนี้เป็นภาษาไทย"));

    assert_eq!((noted.changed, noted.reason), (2, None));
    let items = rig.memories();
    assert!(items
        .iter()
        .all(|item| item.tier == Tier::Session && item.author == "mini_brain"));
    let expected = [
        (Category::Goal, "ช่วยสรุปรายงานนี้".to_owned()),
        (Category::Constraint, "เป็นภาษาไทย".to_owned()),
    ];
    assert_eq!(rig.kept(), expected);
}

#[test]
fn fr_mem_02_words_cut_out_of_a_no_are_left_out() {
    let source = "เราไม่ควรใช้ MySQL แล้ว, ใช้ Go นะ. Do not use Redis.";
    let answer = found(&[
        ("decision", "ใช้ MySQL"),
        ("decision", "ใช้ Go"),
        ("decision", "use Redis"),
        ("constraint", "ไม่ควรใช้ MySQL"),
    ]);

    let kept: Vec<String> = parse(&answer, source)
        .unwrap()
        .into_iter()
        .map(|n| n.text)
        .collect();

    assert_eq!(kept, ["ใช้ Go", "ไม่ควรใช้ MySQL"]);
    for source in [
        "We no longer use Redis",
        "Do not under any circumstances use Redis",
        "Don’t use Redis",
    ] {
        let answer = found(&[("decision", "use Redis")]);
        assert!(parse(&answer, source).unwrap().is_empty(), "{source}");
    }
    for source in [
        "ห้ามแก้โฟลเดอร์ legacy\nใช้ PostgreSQL",
        "ห้ามแก้โฟลเดอร์ legacy ใช้ PostgreSQL",
        "Do not touch legacy\nใช้ PostgreSQL",
    ] {
        let answer = found(&[("decision", "ใช้ PostgreSQL")]);
        assert_eq!(parse(&answer, source).unwrap().len(), 1, "{source}");
    }
}

#[test]
fn fr_mem_02_words_the_user_did_not_say_are_left_out() {
    let server = endpoint(&found(&[
        ("goal", "ทำเว็บขายของ"),
        ("constraint", "ต้องใช้ React"),
        ("decision", "เว็บ"),
    ]));
    let rig = Rig::new("mem-made-up", &server.url);

    rig.note(&rig.finished("อยากทำเว็บขายของ"));

    assert_eq!(
        rig.kept(),
        [
            (Category::Goal, "ทำเว็บขายของ".to_owned()),
            (Category::Decision, "เว็บ".to_owned())
        ]
    );
}

#[test]
fn fr_mem_06_tc_mem_008_a_message_with_a_secret_never_reaches_the_model() {
    let server = endpoint(&found(&[("constraint", "ห้ามแก้ /prod")]));
    let rig = Rig::new("mem-safe", &server.url);

    rig.finished("ใช้ Rust\nรหัสผ่านของ DB คือ\nTigerTiger");
    rig.finished("ฉันเป็นโรคเบาหวาน");
    rig.note(&rig.finished("ห้ามแก้ /prod"));

    let requests = server.requests();
    let chat = requests.iter().find(|r| r.starts_with(CHAT)).unwrap();
    assert_eq!(sent_user(chat)["trusted"]["user_message"], "ห้ามแก้ /prod");
    assert_eq!(
        rig.kept(),
        [
            (Category::Constraint, "ห้ามแก้ /prod".to_owned()),
            (Category::RelatedPath, "/prod".to_owned())
        ]
    );
}

#[test]
fn fr_mem_06_an_order_or_a_sensitive_message_asks_no_model() {
    let server = endpoint(&found(&[]));
    let rig = Rig::new("mem-no-call", &server.url);

    for text in ["จำไว้ว่าฉันชอบคำตอบสั้น", "รหัสผ่านคือ Tiger#2026"]
    {
        assert_eq!(rig.note(&rig.finished(text)), Noted::default());
    }

    assert_eq!(asked(&server, CHAT), 0);
    assert_eq!(rig.kept(), []);
}

#[test]
fn fr_mem_02_with_mini_brain_off_nothing_is_read_or_asked() {
    let server = endpoint(&found(&[("goal", "ทำเว็บ")]));
    let rig = Rig::new("mem-off", &server.url);
    let turn = rig.finished("ทำเว็บ");
    let switch = |enabled| {
        let store = rig.store.lock().unwrap();
        let chat = &rig.conversation;
        store.save_chat_brain_enabled(chat, enabled).unwrap();
    };

    switch(Some(false));
    assert_eq!(rig.note(&turn).reason, Some("off"));
    switch(None);
    rig.set(json!({ "enabled": false })).unwrap();
    assert_eq!(rig.note(&turn).reason, Some("off"));
    assert_eq!(asked(&server, CHAT), 0);

    rig.set(json!({ "enabled": true })).unwrap();
    assert_eq!(rig.note(&turn).changed, 1);
    assert_eq!(rig.note(&turn).reason, Some("nothing_new"));
}

#[test]
fn fr_brain_03_fr_mem_02_said_while_off_is_not_read_when_it_is_on_before_the_answer_ends() {
    let server = endpoint(&found(&[("decision", "ใช้ Go")]));
    for name in ["function", "app", "chat"] {
        let rig = Rig::new(&format!("mem-off-{name}"), &server.url);
        rig.switch_notes(name, false);
        let turn = rig.turn("ใช้ Go");
        rig.recall(&turn);

        rig.switch_notes(name, true);
        rig.answer(&turn);

        assert_eq!(rig.note(&turn).reason, Some("nothing_new"), "{name}");
        assert_eq!(rig.kept(), [], "{name}");
    }
    assert_eq!(asked(&server, CHAT), 0);
}

#[test]
fn fr_brain_03_fr_mem_02_said_while_off_is_not_read_after_the_app_closed_midway() {
    let server = endpoint(&found(&[]));
    let rig = Rig::new("mem-off-closed", &server.url);
    rig.switch_notes("function", false);
    rig.recall(&rig.turn("ใช้ Go"));
    rig.store.lock().unwrap().recover_interrupted().unwrap();
    rig.switch_notes("function", true);

    rig.note(&rig.finished("ทำเว็บต่อ"));

    assert_eq!(read_last(&server), "ทำเว็บต่อ");
}

/// Its notes failed or were cancelled, and then came a message with the notes off.
#[test]
fn fr_brain_03_fr_mem_02_said_while_on_and_not_read_yet_is_read_after_an_off_turn() {
    let server = endpoint(&found(&[]));
    let rig = Rig::new("mem-off-between", &server.url);
    let first = rig.turn("ทำเว็บ");
    rig.recall(&first);
    rig.answer(&first);
    rig.switch_notes("function", false);
    let off = rig.turn("ใช้ Go");
    rig.recall(&off);
    rig.answer(&off);
    assert_eq!(rig.note(&off).reason, Some("off"));
    rig.switch_notes("function", true);

    rig.note(&rig.finished("ทำต่อ"));

    assert_eq!(read_last(&server), "ทำเว็บ\nทำต่อ");
}

/// The memory goes with the turn only after the user chose between the two wordings.
#[test]
fn fr_brain_03_fr_mem_02_said_while_off_is_not_read_when_it_is_on_before_the_wording_is_chosen() {
    let server = endpoint(r#"{"intent":"question"}"#);
    let rig = Rig::new("mem-off-wording", &server.url);
    rig.switch_notes("function", false);
    let turn = rig.turn("ใช้ Go");
    let run = super::super::run(&rig.store, &rig.secrets, &rig.brain, &turn, false);
    tauri::async_runtime::block_on(run).unwrap();

    rig.switch_notes("function", true);
    rig.recall(&turn);
    rig.answer(&turn);

    assert_eq!(rig.note(&turn).reason, Some("nothing_new"));
}

#[test]
fn fr_brain_03_fr_mem_02_a_mark_that_cannot_be_kept_does_not_stop_the_message() {
    let rig = Rig::bare("mem-off-fails");
    rig.switch_notes("function", false);
    let turn = rig.turn("จำไว้ว่าฉันใช้ tab");
    let sql = "CREATE TRIGGER no_mark BEFORE UPDATE OF memory_read_at ON turns \
               BEGIN SELECT RAISE(ABORT, 'full'); END";
    let store = rig.store.lock().unwrap();
    store.conn().execute_batch(sql).unwrap();

    let memory = for_turn(&store, &turn, true).unwrap();

    assert_eq!(memory.items.len(), 1);
    // The app writes a line in its log.
    assert!(memory.is_mark_lost);
}

#[test]
fn fr_mem_02_a_broken_answer_changes_nothing_and_the_turn_is_read_again() {
    for bad in [
        "ไม่รู้",
        r#"{"items":[{"type":"note","text":"ทำเว็บ"}]}"#,
        r#"{"items":[],"more":1}"#,
    ] {
        let server = endpoint(bad);
        let rig = Rig::new("mem-broken", &server.url);
        let turn = rig.finished("ทำเว็บ");

        assert_eq!(rig.note(&turn).reason, Some("off_schema"));

        let store = rig.store.lock().unwrap();
        assert_eq!(store.memory_source(&turn).unwrap().texts, ["ทำเว็บ"]);
    }
}

#[test]
fn fr_mem_02_fr_brain_08_the_call_is_recorded_without_slowing_the_measured_pace() {
    let server = endpoint(&found(&[]));
    let rig = Rig::new("mem-usage", &server.url);

    rig.note(&rig.finished("สวัสดี"));

    assert_eq!(rig.brain_usage(), [(Some(0), Some(120))]);
    let store = rig.store.lock().unwrap();
    let sql = "SELECT turn_id FROM usage_records WHERE kind = 'brain'";
    let turn: Option<String> = store.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(turn, None);
}

#[test]
fn fr_mem_02_the_next_question_stops_the_notes_and_takes_its_turn() {
    let server = Fake {
        content: found(&[("goal", "ทำเว็บ")]),
        chat_delay: Duration::from_secs(2),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("mem-stop", &server.url);
    let turn = rig.finished("ทำเว็บ");
    let next = rig.turn("แล้วใช้สีอะไรดี");

    let noted = std::thread::scope(|scope| {
        let notes = scope.spawn(|| rig.note(&turn));
        while asked(&server, CHAT) == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        let asked_next = crate::brain::run(&rig.store, &rig.secrets, &rig.brain, &next, true);
        tauri::async_runtime::block_on(asked_next).unwrap();
        notes.join().unwrap()
    });

    assert_eq!(noted.reason, Some("cancelled"));
    assert_eq!(rig.kept(), []);
}

#[test]
fn fr_mem_02_a_computer_too_slow_is_left_alone_after_two_tries() {
    let server = Fake {
        content: found(&[("goal", "ทำเว็บ")]),
        chat_delay: LIMIT + Duration::from_secs(1),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("mem-slow", &server.url);

    let turn = rig.finished("ทำเว็บ");
    let reasons = [0, 1, 2].map(|_| rig.note(&turn).reason);

    assert_eq!(
        reasons,
        [Some("timeout"), Some("timeout"), Some("too_slow")]
    );
    assert_eq!(asked(&server, CHAT), usize::from(MAX_TIMEOUTS));
}

#[test]
fn fr_mem_02_tc_mem_003_paths_are_found_by_code() {
    let text = r"แก้ src/app/main.rs และ C:\work\erp\index.html กับ README.md ห้ามแตะ /prod หรือ docs/* ส่วน and/or 24/7 v1.2 ไม่ใช่";
    let expected = [
        "src/app/main.rs",
        r"C:\work\erp\index.html",
        "README.md",
        "/prod",
        "docs/*",
    ];
    assert_eq!(paths_in(text), expected);
    assert!(paths_in("ดูที่ https://example.com/a/b.html").is_empty());
}

#[test]
fn nfr_perf_06_of_a_long_message_the_start_and_the_end_are_read() {
    let long = "ก".repeat(5000);
    assert_eq!(readable(&long).chars().count(), START_CHARS + END_CHARS + 1);
}
