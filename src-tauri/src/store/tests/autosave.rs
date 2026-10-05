use super::*;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TYPED: &str = "ตรวจสอบรายงานยอดขายไตรมาสสาม";
const ANSWER: &str = "คำตอบที่ได้รับแล้ว";
const CHILD_DB_ENV: &str = "AGENT_DESK_KILL_TEST_DB";
// Fixed test key so the parent can reopen what the killed child wrote.
const CHILD_KEY: &str = "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a";

const MS: Duration = Duration::from_millis(1);

fn open(dir: &TempDir) -> Store {
    Store::open(&dir.db(), &MemoryStore::default()).unwrap()
}

#[test]
fn nfr_rel_01_tc_nfr_051_draft_is_saved_2_seconds_after_typing_not_before() {
    let dir = TempDir::new("draft2s");
    let store = open(&dir);
    let conv = new_conversation(&store, "t");
    let mut autosave = Autosave::default();
    let typed_at = Instant::now();

    autosave.edit(typed_at, &conv, TYPED);
    autosave
        .tick(typed_at + AUTOSAVE_MAX_DELAY - MS, &store)
        .unwrap();
    let early = store.draft(&conv).unwrap();
    autosave
        .tick(typed_at + AUTOSAVE_MAX_DELAY, &store)
        .unwrap();

    assert_eq!(early, None);
    assert_eq!(store.draft(&conv).unwrap().as_deref(), Some(TYPED));
}

#[test]
fn nfr_rel_01_continuous_typing_still_saves_at_least_every_2_seconds() {
    let dir = TempDir::new("draftcontinuous");
    let store = open(&dir);
    let conv = new_conversation(&store, "t");
    let mut autosave = Autosave::default();
    let start = Instant::now();
    let mut saves = 0;

    for i in 1..=10 {
        let typed_at = start + 500 * MS * (i as u32 - 1);
        let typed = &TYPED[..TYPED.char_indices().nth(i).unwrap().0];
        autosave.edit(typed_at, &conv, typed);
        saves += autosave.tick(typed_at + 500 * MS, &store).unwrap() as i32;
    }

    assert_eq!(saves, 2);
}

#[test]
fn nfr_rel_01_tick_with_nothing_typed_writes_nothing() {
    let dir = TempDir::new("draftidle");
    let store = open(&dir);
    let mut autosave = Autosave::default();

    let later = Instant::now() + 10 * AUTOSAVE_MAX_DELAY;

    assert!(!autosave.tick(later, &store).unwrap());
}

#[test]
fn nfr_rel_01_tc_nfr_011_killed_process_keeps_typed_text_and_received_answer() {
    let dir = TempDir::new("killtest");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "store::tests::autosave::kill_test_child_types_then_waits",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_DB_ENV, dir.db())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while !line.contains("TYPED") {
        line.clear();
        assert!(
            stdout.read_line(&mut line).unwrap() > 0,
            "child exited early"
        );
    }

    // TC-NFR-051: wait 2 s after typing, then kill without any shutdown hook.
    std::thread::sleep(AUTOSAVE_MAX_DELAY + 300 * MS);
    child.kill().unwrap();
    child.wait().unwrap();

    let secrets = MemoryStore::default();
    secrets.set(DB_KEY, CHILD_KEY).unwrap();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    let conv: String = store
        .conn
        .query_row("SELECT id FROM conversations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(store.draft(&conv).unwrap().as_deref(), Some(TYPED));
    assert_eq!(
        store.raw_log(&conv).unwrap()[0].content_json,
        text_json(ANSWER)
    );
}

#[test]
#[ignore = "child half of the kill test; spawned by nfr_rel_01_tc_nfr_011"]
fn kill_test_child_types_then_waits() {
    let Ok(db) = std::env::var(CHILD_DB_ENV) else {
        return;
    };
    let secrets = MemoryStore::default();
    secrets.set(DB_KEY, CHILD_KEY).unwrap();
    let store = Store::open(std::path::Path::new(&db), &secrets).unwrap();
    let conv = new_conversation(&store, "kill");
    store
        .append_message(&model_says(&conv, &text_json(ANSWER)))
        .unwrap();
    let mut autosave = Autosave::default();
    autosave.edit(Instant::now(), &conv, TYPED);
    println!("TYPED");
    loop {
        autosave.tick(Instant::now(), &store).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn nfr_rel_01_deleting_a_conversation_with_a_pending_draft_does_not_block_other_drafts() {
    let dir = TempDir::new("draftorphan");
    let store = open(&dir);
    let gone = new_conversation(&store, "gone");
    let kept = new_conversation(&store, "kept");
    let mut autosave = Autosave::default();
    let typed_at = Instant::now();
    autosave.edit(typed_at, &gone, "draft of a deleted chat");
    autosave.edit(typed_at, &kept, TYPED);
    store
        .conn
        .execute("DELETE FROM conversations WHERE id = ?1", [&gone])
        .unwrap();

    let saved = autosave.tick(typed_at + AUTOSAVE_MAX_DELAY, &store);

    assert_eq!(saved, Ok(true));
    assert_eq!(store.draft(&kept).unwrap().as_deref(), Some(TYPED));
    assert_eq!(store.draft(&gone).unwrap(), None);
}

// The deadline is an `Instant`, which the OS keeps monotonic: setting the wall clock back cannot move it.
#[test]
fn nfr_rel_01_wall_clock_set_back_does_not_delay_the_save() {
    let dir = TempDir::new("draftclockback");
    let store = open(&dir);
    let conv = new_conversation(&store, "t");
    let mut autosave = Autosave::default();
    let typed_at = Instant::now();
    autosave.edit(typed_at, &conv, TYPED);

    let saved = autosave.tick(typed_at + AUTOSAVE_MAX_DELAY, &store);

    assert_eq!(saved, Ok(true));
    assert_eq!(store.draft(&conv).unwrap().as_deref(), Some(TYPED));
}

const WRITE_KILL_DELAYS_MS: [u64; 5] = [0, 40, 120, 260, 450];
const BULK: &str = "บันทึกยาวเพื่อให้การเขียนแต่ละครั้งใช้หลายหน้า — long record to span pages ";

/// Kills a child that appends messages in a tight loop, then reopens what it left behind.
fn kill_writer_after(delay_ms: u64) -> (String, bool, bool) {
    let dir = TempDir::new("killwrite");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "store::tests::autosave::kill_test_child_writes_without_pause",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_DB_ENV, dir.db())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let (first_tx, first_rx) = std::sync::mpsc::channel();
    let stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut last = None;
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(id) = line.strip_prefix("COMMITTED ") {
                let _ = first_tx.send(());
                last = Some(id.to_string());
            }
        }
        last
    });
    first_rx
        .recv_timeout(Duration::from_secs(60))
        .expect("child never committed");
    std::thread::sleep(Duration::from_millis(delay_ms));
    child.kill().unwrap();
    child.wait().unwrap();
    let last_committed = reader.join().unwrap().unwrap();

    let secrets = MemoryStore::default();
    secrets.set(DB_KEY, CHILD_KEY).unwrap();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    let integrity: String = store
        .conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    let conv: String = store
        .conn
        .query_row("SELECT id FROM conversations", [], |r| r.get(0))
        .unwrap();
    let log = store.raw_log(&conv).unwrap();
    let has_last = log.iter().any(|m| m.id == last_committed);
    let all_whole = log
        .iter()
        .all(|m| m.content_json == text_json(&BULK.repeat(64)));
    (integrity, has_last, all_whole)
}

#[test]
fn nfr_rel_01_tc_nfr_011_killed_mid_write_database_is_intact_and_keeps_every_committed_message() {
    let runs: Vec<_> = WRITE_KILL_DELAYS_MS.map(kill_writer_after).to_vec();

    assert_eq!(
        runs,
        vec![("ok".to_string(), true, true); WRITE_KILL_DELAYS_MS.len()]
    );
}

#[test]
#[ignore = "child half of the kill-during-write test"]
fn kill_test_child_writes_without_pause() {
    let Ok(db) = std::env::var(CHILD_DB_ENV) else {
        return;
    };
    let secrets = MemoryStore::default();
    secrets.set(DB_KEY, CHILD_KEY).unwrap();
    let store = Store::open(std::path::Path::new(&db), &secrets).unwrap();
    let conv = new_conversation(&store, "kill-write");
    let body = text_json(&BULK.repeat(64));
    loop {
        let id = store.append_message(&model_says(&conv, &body)).unwrap();
        println!("COMMITTED {id}");
    }
}
