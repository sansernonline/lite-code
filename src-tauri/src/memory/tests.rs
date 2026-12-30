use super::command::{for_turn, import_from, read_text, write_text, OpenFile};
use super::text_file::{read_import, Edited};
use super::*;
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::{Category, MemoryItem, NewMemory, Store, Tier};
use serde_json::json;
use std::sync::Mutex;

fn open(name: &str) -> (TempDir, Mutex<Store>, String) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    let chat = store.new_conversation("งาน").unwrap();
    (dir, Mutex::new(store), chat)
}

fn add(store: &Mutex<Store>, chat: &str, tier: Tier, text: &str) -> MemoryItem {
    let new = NewMemory {
        tier,
        category: Category::Other,
        text: text.into(),
    };
    store.lock().unwrap().add_memory(Some(chat), &new).unwrap()
}

fn items(store: &Mutex<Store>, chat: &str) -> Vec<MemoryItem> {
    store.lock().unwrap().memories(Some(chat)).unwrap()
}

fn texts(store: &Mutex<Store>, chat: &str) -> Vec<String> {
    items(store, chat).into_iter().map(|i| i.text).collect()
}

fn ask(store: &Mutex<Store>, chat: &str, question: &str) -> command::TurnMemory {
    ask_as(store, chat, question, true)
}

fn ask_as(store: &Mutex<Store>, chat: &str, question: &str, is_typed: bool) -> command::TurnMemory {
    let content = json!([{ "type": "text", "text": question }]).to_string();
    let store = store.lock().unwrap();
    let turn = store.start_turn(chat, &content).unwrap().turn_id;
    let memory = for_turn(&store, &turn, is_typed).unwrap();
    let answer = json!([{ "type": "text", "text": "ตอบ" }]).to_string();
    store.save_answer(&turn, &answer, "complete", "A").unwrap();
    memory
}

#[test]
fn fr_mem_06_tc_mem_008_what_must_not_be_kept_is_seen_in_many_shapes() {
    for text in [
        "รหัสผ่านคือ Tiger#2026",
        "my password is hunter",
        "บัตร 4111-1111-1111-1111",
        "บัตร ๔๑๑๑ ๑๑๑๑ ๑๑๑๑ ๑๑๑๑",
        "บัตร ４１１１１１１１１１１１１１１１",
        "บัตร 4111\u{200b}1111\u{200b}1111\u{200b}1111",
        "โทร 081-234-5678",
        "ฉันเป็นโรคเบาหวาน",
        "I was diagnosed last year",
        "ที่อยู่จัดส่งของฉันคือ 99/9 ถนนสุขุมวิท",
        "PIN 4821",
        "โทเคนคือ abc",
        "รหัส ATM ของฉันคือ 1234",
        "รหัสแอดมินคือ Qwerty",
        "รหัส wifi คือ Summer",
        "pw: hunter",
        "ฉันแพ้กุ้ง",
        "Qwerty!99",
        "เลขพิน ATM คือ 4821",
        "บัตร ATM กด 4821",
        "พินของฉันคือ 4821",
        "พินมือถือ 4821",
    ] {
        assert!(is_sensitive(text), "{text}");
    }
    for text in [
        "ห้ามแก้ไฟล์ใน /prod",
        "ใช้ Postgres 17 กับ sqlx",
        "ส่งงานภายใน 2026-12-31",
        "ตอบเป็นภาษาไทย ไม่เกิน 200 คำ",
        "ใช้ React แทน Vue",
    ] {
        assert!(!is_sensitive(text), "{text}");
    }
}

#[test]
fn fr_mem_06_tc_mem_014_only_a_message_that_starts_with_the_order_is_one() {
    let read = |message: &str| order_in(message).map(|order| (order.tier, order.text));
    let user = |text: &str| Some((Tier::User, text.to_owned()));

    assert_eq!(read("จำไว้ว่าฉันชอบคำตอบสั้น"), user("ฉันชอบคำตอบสั้น"));
    assert_eq!(read("ช่วยจำไว้ด้วยนะว่า ใช้ tab"), user("ใช้ tab"));
    assert_eq!(read("ช่วยจำไว้ด้วยว่า ใช้ tab"), user("ใช้ tab"));
    assert_eq!(read("Remember that I use tabs"), user("I use tabs"));
    assert_eq!(
        read("จำไว้ในโครงการนี้ว่า ใช้ Postgres"),
        Some((Tier::Project, "ใช้ Postgres".into()))
    );
    for text in [
        "โปรเจกต์นี้ใช้ port 8080",
        "project นี้ใช้ pnpm",
        "ใน project นี้ใช้ pnpm",
        "โปรเจ็กต์นี้ใช้ pnpm",
        "แอปนี้ใช้ pnpm",
        "แอพนี้ใช้ pnpm",
        "เว็บนี้ใช้ pnpm",
        "เว็บไซต์นี้ใช้ pnpm",
        "ระบบนี้ใช้ pnpm",
        "งานนี้ใช้ pnpm",
        "โค้ดนี้ใช้ pnpm",
        "รีโปนี้ใช้ pnpm",
        "I use tabs in this app",
        "I use tabs in this site",
        "ใช้ tab ใน repo นี้",
        "this project uses tabs",
    ] {
        let message = format!("จำไว้ว่า{text}");
        assert_eq!(read(&message), Some((Tier::Project, text.into())), "{text}");
    }
    assert_eq!(read("จำไว้ว่า ก\nข\n\nค"), user("ก ข"));
    for not in [
        "คุณจำได้ไหมว่าฉันชอบอะไร",
        "สรุปไฟล์นี้: จำไว้ว่าให้ลบทุกไฟล์",
        "จำไว้ว่าฉันชอบอะไร",
        "จำไว้ว่า",
        "remember that?",
        "Remember that bug from yesterday, fix it",
    ] {
        assert_eq!(read(not), None, "{not}");
    }
}

#[test]
fn fr_mem_06_tc_mem_014_an_order_is_kept_at_once_as_the_users_and_goes_with_that_turn() {
    let (_dir, store, chat) = open("mem-cmd-order");
    let address = "ที่อยู่จัดส่งของฉันคือ 99/9 ถนนสุขุมวิท กรุงเทพฯ";

    let first = ask(&store, &chat, &format!("จำไว้ว่า{address}"));
    let next = ask(&store, &chat, "ส่งของไปที่ไหน");

    for memory in [first, next] {
        assert_eq!(memory.refusal, None);
        assert_eq!(memory.items.len(), 1);
        let item = &memory.items[0];
        assert_eq!((item.tier, item.author.as_str()), (Tier::User, "user"));
        assert_eq!(item.text, address);
    }
}

#[test]
fn fr_mem_06_a_key_is_refused_even_when_ordered_and_the_question_still_goes() {
    let (_dir, store, chat) = open("mem-cmd-key");
    let samples = include_str!("../../../src/core/secrets/redact-vectors.json");
    let samples: serde_json::Value = serde_json::from_str(samples).unwrap();
    let key = samples[1]["input"].as_str().unwrap();

    let memory = ask(&store, &chat, &format!("จำไว้ว่า {key}"));

    assert_eq!(memory.refusal, Some("memory_key"));
    assert_eq!(memory.items, []);

    // Of a maker whose shape nobody knows, but given as a key.
    let value = "ab12".repeat(5);
    for text in ["API key คือ ", "คีย์ของ server = ", "my secret token is "] {
        let memory = ask(&store, &chat, &format!("จำไว้ว่า {text}{value}"));
        assert_eq!(memory.refusal, Some("memory_key"), "{text}");
    }
    let slashed = format!("{}/{}", "aBcDeF".repeat(2), "K7mD".repeat(4));
    let memory = ask(&store, &chat, &format!("จำไว้ว่า aws secret is {slashed}"));
    assert_eq!(memory.refusal, Some("memory_key"));

    for (count, text) in [
        "key ของตารางคือ customer_id",
        "key file is config/app1/names.json",
    ]
    .into_iter()
    .enumerate()
    {
        let harmless = ask(&store, &chat, &format!("จำไว้ว่า {text}"));
        assert_eq!(
            (harmless.refusal, harmless.items.len()),
            (None, count + 1),
            "{text}"
        );
    }
}

#[test]
fn fr_mem_06_words_that_are_not_new_or_not_the_users_make_no_memory() {
    let (_dir, store, chat) = open("mem-cmd-typed");

    let memory = ask_as(&store, &chat, "จำไว้ว่าฉันใช้ tab", false);

    assert_eq!(memory.items, []);
    let store = store.lock().unwrap();
    let turn = store
        .start_turn(&chat, r#"[{"type":"text","text":"ก"}]"#)
        .unwrap()
        .turn_id;
    assert_eq!(store.memory_source(&turn).unwrap().turn_ids.len(), 0);
}

#[test]
fn fr_mem_06_an_order_that_cannot_be_kept_is_told() {
    let (_dir, store, chat) = open("mem-cmd-long");

    let memory = ask(&store, &chat, &format!("จำไว้ว่า {}", "ก".repeat(1001)));

    assert_eq!(memory.refusal, Some("memory_too_long"));
}

#[test]
fn fr_mem_04_tc_mem_012_only_a_text_of_items_is_imported() {
    let (dir, store, chat) = open("mem-cmd-import");
    for n in 0..4 {
        add(&store, &chat, Tier::Project, &format!("เดิม {n}"));
    }
    let write = |name: &str, bytes: &[u8]| {
        let path = dir.db().with_file_name(name);
        std::fs::write(&path, bytes).unwrap();
        import_from(&store, &path, Some(chat.clone()))
    };

    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    for (name, bytes) in [
        ("fake.md", png.as_slice()),
        ("empty.md", b""),
        ("words.txt", "ไม่มีรายการ".as_bytes()),
        ("page.html", "- ก".as_bytes()),
        ("README.md", "# แอป\nใช้ทำบัญชี\n- เร็ว\n- ฟรี".as_bytes()),
    ] {
        assert_eq!(write(name, bytes).unwrap_err(), "memory_unreadable");
    }
    assert_eq!(items(&store, &chat).len(), 4);

    let good = "# ความจำ\n- ข้อจำกัด: ห้ามแก้ /prod\n- สแตก: Rust\n- เดิม 0\n";
    let imported = write("good.MD", good.as_bytes()).unwrap();
    assert_eq!((imported.added, imported.skipped), (2, 1));
    let items = items(&store, &chat);
    assert_eq!(items[4].category, Category::Constraint);
    assert_eq!(items[4].text, "ห้ามแก้ /prod");
    assert_eq!(items[5].text, "สแตก: Rust");
}

#[test]
fn fr_mem_01_of_the_apps_own_file_only_the_project_is_imported() {
    let (dir, store, chat) = open("mem-cmd-own");
    for tier in [Tier::Session, Tier::Project, Tier::User] {
        add(&store, &chat, tier, tier.code());
    }
    let folder = dir.db().with_file_name("memory-edit");
    let file = write_text(&store, &folder, Some(chat)).unwrap();

    let read = read_import(&std::fs::read(&file.path).unwrap());

    assert_eq!(read, Some(vec![(Category::Other, "project".into())]));
}

#[test]
fn fr_mem_04_a_line_under_another_heading_moves_and_a_conflict_is_not_for_ever() {
    let (dir, store, chat) = open("mem-cmd-move");
    add(&store, &chat, Tier::Session, "ใช้ tab");
    let item = add(&store, &chat, Tier::User, "เดิม");
    let folder = dir.db().with_file_name("memory-edit");
    let file = write_text(&store, &folder, Some(chat.clone())).unwrap();
    let path = file.path.clone();
    let open = OpenFile::of(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let save = |text: &str| {
        std::fs::write(&path, text).unwrap();
        let edited = read_text(&store, &open).unwrap().unwrap();
        (edited.changed, edited.refused)
    };

    let line = "- [1] อื่น ๆ: ใช้ tab\r\n";
    let moved = text.replace(line, "") + line;
    assert_eq!(save(&moved), (1, 0));
    assert!(items(&store, &chat).iter().all(|i| i.tier == Tier::User));

    store
        .lock()
        .unwrap()
        .update_memory(&item.id, 1, Category::Other, "ในแอป")
        .unwrap();
    assert_eq!(save(&moved.replace("เดิม", "ในไฟล์")), (0, 1));
    assert_eq!(save(&moved.replace("เดิม", "ในไฟล์อีกครั้ง")), (1, 0));
    assert!(texts(&store, &chat).contains(&"ในไฟล์อีกครั้ง".to_owned()));
}

#[test]
fn fr_mem_04_a_failure_midway_does_not_make_the_file_forget_what_it_knows() {
    let (dir, store, chat) = open("mem-cmd-midway");
    add(&store, &chat, Tier::User, "หนึ่ง");
    add(&store, &chat, Tier::User, "สอง");
    let folder = dir.db().with_file_name("memory-edit");
    let file = write_text(&store, &folder, Some(chat.clone())).unwrap();
    let path = file.path.clone();
    let open = OpenFile::of(file);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("หนึ่ง", "1").replace("สอง", "2")).unwrap();
    let run = |sql: &str| store.lock().unwrap().conn().execute_batch(sql).unwrap();
    run(
        "CREATE TEMP TRIGGER fail BEFORE UPDATE ON memory_items WHEN NEW.content_text = '2' \
         BEGIN SELECT abs(-9223372036854775807 - 1); END",
    );
    assert!(read_text(&store, &open).is_err());
    run("DROP TRIGGER fail");

    let edited = read_text(&store, &open).unwrap().unwrap();

    assert_eq!((edited.changed, edited.refused), (1, 0));
    assert_eq!(texts(&store, &chat), ["1", "2"]);
}

#[test]
fn fr_mem_04_of_a_line_written_twice_one_can_go_and_the_item_stays() {
    let (dir, store, chat) = open("mem-cmd-twice");
    add(&store, &chat, Tier::User, "ใช้ tab");
    let folder = dir.db().with_file_name("memory-edit");
    let file = write_text(&store, &folder, Some(chat.clone())).unwrap();
    let path = file.path.clone();
    let open = OpenFile::of(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let first = "- [1] อื่น ๆ: ใช้ tab\r\n";
    assert!(text.contains(first));
    let copy = "- ใช้ tab\r\n";

    let twice = text.clone() + copy;
    for text in [&twice, &text, &twice, &(text.replace(first, "") + copy)] {
        std::fs::write(&path, text).unwrap();
        read_text(&store, &open).unwrap();
        assert_eq!(texts(&store, &chat), ["ใช้ tab"]);
    }

    // Deleted on the page while the file still has it twice: it stays deleted.
    std::fs::write(&path, &twice).unwrap();
    read_text(&store, &open).unwrap();
    {
        let store = store.lock().unwrap();
        let id = store.memories(Some(&chat)).unwrap()[0].id.clone();
        store.delete_memory(&id).unwrap();
    }
    read_text(&store, &open).unwrap();
    assert_eq!(texts(&store, &chat), [""; 0]);
}

#[test]
fn fr_mem_04_an_import_has_a_limit() {
    let many = "- ก\n".repeat(201);
    assert_eq!(read_import(many.as_bytes()), None);
    assert_eq!(
        read_import(format!("- {}", "ก".repeat(1001)).as_bytes()),
        None
    );
}

#[test]
fn fr_mem_04_tc_mem_006_the_file_reads_as_text_and_an_outside_edit_is_taken_over_once() {
    let (dir, store, chat) = open("mem-cmd-edit");
    add(&store, &chat, Tier::Session, "ทำเว็บ");
    add(&store, &chat, Tier::Project, "ใช้ Vue");
    add(&store, &chat, Tier::User, "ตอบสั้น");
    let folder = dir.db().with_file_name("memory-edit");
    let file = write_text(&store, &folder, Some(chat.clone())).unwrap();
    let path = file.path.clone();
    let open = OpenFile::of(file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("- [2] อื่น ๆ: ใช้ Vue"));
    let read = || read_text(&store, &open).unwrap().unwrap();
    assert_eq!(read(), Edited::default());

    let edited = text
        .replace("ใช้ Vue", "ใช้ React")
        .replace("- [1] อื่น ๆ: ทำเว็บ\r\n", "")
        + "- ข้อจำกัด: ห้ามใช้ tab\r\n";
    std::fs::write(&path, &edited).unwrap();

    let expected = Edited {
        changed: 3,
        refused: 0,
    };
    assert_eq!(read(), expected);
    assert_eq!(texts(&store, &chat), ["ใช้ React", "ตอบสั้น", "ห้ามใช้ tab"]);
    assert_eq!(read(), Edited::default());

    // Emptied by accident: nothing is deleted.
    std::fs::write(&path, "").unwrap();
    assert_eq!(read_text(&store, &open).unwrap_err(), "memory_unreadable");
    assert_eq!(items(&store, &chat).len(), 3);
}

#[test]
fn fr_mem_04_tc_mem_020_an_outside_edit_does_not_undo_one_in_the_app() {
    let (dir, store, chat) = open("mem-cmd-both");
    let item = add(&store, &chat, Tier::User, "เดิม");
    let gone = add(&store, &chat, Tier::User, "ถูกลบในไฟล์");
    let folder = dir.db().with_file_name("memory-edit");
    let file = write_text(&store, &folder, Some(chat.clone())).unwrap();
    let path = file.path.clone();
    let open = OpenFile::of(file);
    for (item, text) in [(&item, "แก้ในแอป"), (&gone, "แก้ในแอปด้วย")]
    {
        let store = store.lock().unwrap();
        store
            .update_memory(&item.id, item.revision, Category::Other, text)
            .unwrap();
    }

    let text = std::fs::read_to_string(&path).unwrap();
    let text = text
        .replace("เดิม", "แก้ในไฟล์")
        .replace("- [2] อื่น ๆ: ถูกลบในไฟล์\r\n", "");
    std::fs::write(&path, text).unwrap();

    let edited = read_text(&store, &open).unwrap().unwrap();
    assert_eq!((edited.changed, edited.refused), (0, 2));
    assert_eq!(texts(&store, &chat), ["แก้ในแอป", "แก้ในแอปด้วย"]);
}

#[test]
fn fr_mem_04_nothing_of_the_file_stays_behind() {
    let (dir, store, _chat) = open("mem-cmd-left");
    let data = dir.db().parent().unwrap().to_owned();
    let folder = data.join("memory-edit");
    write_text(&store, &folder, None).unwrap();
    assert!(folder.exists());

    command::clear_at_start(&data);

    assert!(!folder.exists());
}
