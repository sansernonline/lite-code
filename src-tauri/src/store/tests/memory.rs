use super::super::{Category, ImportMode, MemoryItem, NewMemory, Note, Tier};
use super::*;
use serde_json::json;

const PROJECT_B: &str = "0198a000-0000-7000-8000-0000000000bb";

fn text(value: &str) -> String {
    json!([{ "type": "text", "text": value }]).to_string()
}

/// A made-up credential of the shared samples.
fn key_sample() -> String {
    let samples = include_str!("../../../../src/core/secrets/redact-vectors.json");
    let samples: serde_json::Value = serde_json::from_str(samples).unwrap();
    samples[1]["input"].as_str().unwrap().into()
}

fn open(name: &str) -> (TempDir, Store, String) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    let chat = store.new_conversation("งาน").unwrap();
    (dir, store, chat)
}

fn item(tier: Tier, category: Category, text: &str) -> NewMemory {
    NewMemory {
        tier,
        category,
        text: text.into(),
    }
}

fn add(store: &Store, chat: &str, tier: Tier, text: &str) -> MemoryItem {
    let new = item(tier, Category::Other, text);
    store.add_memory(Some(chat), &new).unwrap()
}

fn texts(items: &[MemoryItem]) -> Vec<&str> {
    items.iter().map(|item| item.text.as_str()).collect()
}

fn done(store: &Store, chat: &str, question: &str) -> String {
    let turn = store.start_turn(chat, &text(question)).unwrap();
    store
        .save_answer(&turn.turn_id, &text("ตอบ"), "complete", "A")
        .unwrap();
    turn.turn_id
}

fn note(category: Category, text: &str) -> Note {
    Note {
        category,
        text: text.into(),
    }
}

/// A second project; no screen makes one yet.
fn chat_in_project_b(store: &Store) -> String {
    let chat = store.new_conversation("อีกโครงการ").unwrap();
    let sql = "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES (?1, 'B', 1, 1)";
    store.conn().execute(sql, [PROJECT_B]).unwrap();
    let sql = "UPDATE conversations SET workspace_id = ?1 WHERE id = ?2";
    store.conn().execute(sql, [PROJECT_B, &chat]).unwrap();
    chat
}

#[test]
fn fr_mem_01_03_tc_mem_001_002_018_each_tier_is_seen_only_from_its_own_place() {
    let (_dir, store, a) = open("mem-tiers");
    let same_project = store.new_conversation("แชตใหม่").unwrap();
    let b = chat_in_project_b(&store);
    add(&store, &a, Tier::Session, "ของแชตนี้");
    add(&store, &a, Tier::Project, "รหัสโครงการ = ALPHA-77");
    add(&store, &a, Tier::User, "ตอบสั้น ๆ");

    let seen = |chat: &str| {
        let sent = store.use_memories(chat).unwrap();
        assert_eq!(texts(&sent), texts(&store.memories(Some(chat)).unwrap()));
        sent
    };

    let all = ["ของแชตนี้", "รหัสโครงการ = ALPHA-77", "ตอบสั้น ๆ"];
    assert_eq!(texts(&seen(&a)), all);
    assert_eq!(texts(&seen(&same_project)), all[1..]);
    assert_eq!(texts(&seen(&b)), all[2..]);
}

#[test]
fn fr_mem_04_tc_mem_005_what_is_changed_is_used_and_what_is_deleted_is_not() {
    let (_dir, store, chat) = open("mem-edit");
    let kept = add(&store, &chat, Tier::User, "ตอบภาษาอังกฤษ");
    let gone = add(&store, &chat, Tier::User, "ใช้ tab");
    assert_eq!(kept.last_used_at, None);

    let changed = store
        .update_memory(&kept.id, kept.revision, Category::Constraint, "ตอบภาษาไทย")
        .unwrap();
    store.delete_memory(&gone.id).unwrap();

    assert_eq!(
        (changed.revision, changed.category),
        (2, Category::Constraint)
    );
    assert_eq!(texts(&store.use_memories(&chat).unwrap()), ["ตอบภาษาไทย"]);
    assert!(store.memories(None).unwrap()[0].last_used_at.is_some());
}

#[test]
fn fr_mem_04_tc_mem_020_an_edit_of_an_older_version_is_refused_and_the_users_words_then_win() {
    let (_dir, store, chat) = open("mem-conflict");
    let turn = done(&store, &chat, "ทำเว็บ");
    let source = store.memory_source(&turn).unwrap();
    let goal = |text: &str| store.save_notes(&source, &[note(Category::Goal, text)]);
    goal("ทำเว็บ").unwrap();
    let seen = store.memories(Some(&chat)).unwrap().remove(0);
    goal("ทำแอป").unwrap();

    let update = |revision| store.update_memory(&seen.id, revision, Category::Goal, "ทำเว็บขายของ");
    assert_eq!(update(seen.revision), Err(StoreError::MemoryConflict));
    let latest = store.memories(Some(&chat)).unwrap().remove(0);
    assert_eq!((latest.text.as_str(), latest.revision), ("ทำแอป", 2));
    assert_eq!(update(latest.revision).unwrap().author, "user");

    // Mini Brain leaves a goal the user wrote alone.
    assert_eq!(goal("ทำเกม"), Ok(0));
    assert_eq!(
        texts(&store.memories(Some(&chat)).unwrap()),
        ["ทำเว็บขายของ"]
    );
}

#[test]
fn fr_mem_06_tc_mem_008_notes_never_hold_what_is_sensitive_whatever_the_model_said() {
    let (_dir, store, chat) = open("mem-sensitive");
    let source = store.memory_source(&done(&store, &chat, "ก")).unwrap();
    let notes = [
        "รหัสผ่านคือ Tiger#2026",
        "บัตร 4111 1111 1111 1111",
        "ฉันเป็นโรคเบาหวาน",
        &key_sample(),
    ]
    .map(|text| note(Category::Constraint, text));

    assert_eq!(store.save_notes(&source, &notes), Ok(0));
    assert_eq!(store.memories(Some(&chat)).unwrap(), []);
}

#[test]
fn fr_mem_06_what_the_user_orders_is_kept_and_marked_but_never_a_key() {
    let (_dir, store, chat) = open("mem-order");
    let kept = add(&store, &chat, Tier::User, "ฉันแพ้ยาเพนิซิลลิน");
    let key = key_sample();

    let sql = "SELECT explicit_sensitive FROM memory_items";
    let is_marked: bool = store.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert!(is_marked);
    let refused = store.add_memory(Some(&chat), &item(Tier::User, Category::Other, &key));
    assert_eq!(refused, Err(StoreError::MemoryKey));
    let changed = store.update_memory(&kept.id, kept.revision, Category::Other, &key);
    assert_eq!(changed, Err(StoreError::MemoryKey));
}

#[test]
fn fr_mem_02_notes_are_taken_once_from_the_last_turns_that_the_user_wrote() {
    let (_dir, store, chat) = open("mem-source");
    for question in ["หนึ่ง", "สอง", "สาม", "สี่"] {
        done(&store, &chat, question);
    }
    let raw = store.start_turn(&chat, &text("ส่งต้นฉบับ")).unwrap().turn_id;
    store.mark_direct_send(&raw).unwrap();
    store
        .save_answer(&raw, &text("ตอบ"), "complete", "A")
        .unwrap();
    let running = store.start_turn(&chat, &text("ยังไม่จบ")).unwrap();

    let source = store.memory_source(&running.turn_id).unwrap();
    assert_eq!(source.texts, ["สอง", "สาม", "สี่"]);

    store.save_notes(&source, &[]).unwrap();
    let next = store.memory_source(&running.turn_id).unwrap();
    assert_eq!(next.texts, ["หนึ่ง"]);
}

#[test]
fn fr_mem_02_the_oldest_notes_make_room_and_the_users_own_stay() {
    let (_dir, store, chat) = open("mem-room");
    add(&store, &chat, Tier::Session, "ของฉัน");
    let source = store.memory_source(&done(&store, &chat, "ก")).unwrap();
    for n in 0..45 {
        let one = [note(Category::Decision, &format!("ข้อตกลง {n}"))];
        store.save_notes(&source, &one).unwrap();
    }

    let items = store.memories(Some(&chat)).unwrap();
    assert_eq!(items.len(), 41);
    assert_eq!(items[0].text, "ของฉัน");
    assert_eq!(items[1].text, "ข้อตกลง 5");

    // A limit is not pushed out by what comes after it.
    let limit = [note(Category::Constraint, "ห้ามแตะ /prod")];
    store.save_notes(&source, &limit).unwrap();
    for n in 45..90 {
        let one = [note(Category::Decision, &format!("ข้อตกลง {n}"))];
        store.save_notes(&source, &one).unwrap();
    }
    let items = store.memories(Some(&chat)).unwrap();
    assert!(texts(&items).contains(&"ห้ามแตะ /prod"));
}

#[test]
fn fr_mem_01_clearing_the_project_leaves_the_other_tiers_and_projects() {
    let (_dir, store, a) = open("mem-clear");
    let b = chat_in_project_b(&store);
    for tier in [Tier::Session, Tier::Project, Tier::User] {
        add(&store, &a, tier, tier.code());
    }
    add(&store, &b, Tier::Project, "ของ B");

    assert_eq!(store.clear_project_memory(Some(&a)), Ok(1));

    let left = |chat: &str| store.memories(Some(chat)).unwrap();
    assert_eq!(texts(&left(&a)), ["session", "user"]);
    assert_eq!(texts(&left(&b)), ["user", "ของ B"]);
}

#[test]
fn fr_mem_04_tc_mem_012_a_file_is_taken_whole_or_not_at_all_and_marks_the_chats_it_reaches() {
    let (_dir, store, chat) = open("mem-import");
    let line = |text: &str| (Category::Other, text.to_owned());
    let refused = store.import_project_memory(Some(&chat), &[line("ก"), line(&key_sample())]);
    assert_eq!(refused, Err(StoreError::MemoryKey));
    assert_eq!(store.memories(Some(&chat)).unwrap(), []);
    let is_outside = || -> bool {
        let sql = "SELECT has_outside_content FROM conversations WHERE id = ?1";
        store.conn().query_row(sql, [&chat], |r| r.get(0)).unwrap()
    };
    add(&store, &chat, Tier::User, "ของฉัน");
    store.use_memories(&chat).unwrap();
    assert!(!is_outside());

    let lines = [line("ก"), line("ก"), line("ข")];
    assert_eq!(store.import_project_memory(Some(&chat), &lines), Ok(2));
    store.use_memories(&chat).unwrap();

    assert!(is_outside());
}

#[test]
fn fr_mem_01_fr_data_02_memory_travels_and_is_marked_as_from_a_file() {
    let (dir, store, chat) = open("mem-archive");
    for tier in [Tier::Session, Tier::Project, Tier::User] {
        add(&store, &chat, tier, tier.code());
    }
    let turn = done(&store, &chat, "คำของคนอื่น");
    let file = dir.db().with_file_name("all.jsonl");
    store.export_archive(&file).unwrap();
    let (_other, target, _) = open("mem-archive-in");
    target
        .add_memory(None, &item(Tier::User, Category::Other, "ของเดิม"))
        .unwrap();
    archive::import(&target, &file, ImportMode::Replace).unwrap();

    let items = target.memories(Some(&chat)).unwrap();
    assert_eq!(texts(&items), ["session", "project", "user"]);
    let sql = "SELECT count(*) FROM memory_items WHERE is_from_file = 1";
    let marked: i64 = target.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(marked, 3);
    assert!(target.memory_source(&turn).unwrap().turn_ids.is_empty());
}

#[test]
fn fr_mem_06_fr_data_02_a_file_brings_no_memory_the_app_would_not_have_kept() {
    let (dir, store, chat) = open("mem-archive-bad");
    add(&store, &chat, Tier::User, "ใช้ tab");
    let file = dir.db().with_file_name("all.jsonl");
    store.export_archive(&file).unwrap();
    let good = std::fs::read_to_string(&file).unwrap();
    let id = store.memories(None).unwrap().remove(0).id;
    let (_other, target, _) = open("mem-archive-bad-in");

    for (from, to) in [("ใช้ tab", key_sample().as_str()), (&id, "not-an-id")] {
        std::fs::write(&file, good.replace(from, to)).unwrap();
        let brought = archive::import(&target, &file, ImportMode::Merge);
        assert_eq!(brought.unwrap_err(), StoreError::InvalidArchive);
    }
    assert_eq!(target.memories(None).unwrap(), []);
}

#[test]
fn fr_mem_01_a_line_that_cannot_be_kept_is_refused() {
    let (_dir, store, chat) = open("mem-shape");
    for bad in ["", "  ", "\u{7}", &"ก".repeat(1001)] {
        let new = item(Tier::User, Category::Other, bad);
        let added = store.add_memory(Some(&chat), &new);
        assert_eq!(added, Err(StoreError::InvalidRecord));
    }
    let two = add(&store, &chat, Tier::User, "สอง\n  บรรทัด");
    assert_eq!(two.text, "สอง บรรทัด");
    let no_chat = store.add_memory(None, &item(Tier::Session, Category::Other, "ก"));
    assert_eq!(no_chat, Err(StoreError::InvalidRecord));
}
