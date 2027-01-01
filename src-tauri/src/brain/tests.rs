use super::*;
use crate::providers::tests::{answer, Server};
use crate::providers::{Place, LIST_LIMIT};
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::{ConnectionRow, ImportMode, NewEvalRun, NewUsage, Store};
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod after;
mod functions;
mod pause;

const GOOD: &str = r#"{"intent":"code_edit"}"#;
const V1: &str = r#"{"schema_version":"1","abstain":false,"intent":"code_edit","confidence":0.9,"needs_files":true,"needs_web":false,"ambiguous":false}"#;
pub(super) const ID: &str = "0198a000-0000-7000-8000-000000000001";
const MODEL: &str = "ministral-3:3b";
const OTHER: &str = "0198a000-0000-7000-8000-000000000003";

/// What the fake runtime has and says.
#[derive(Clone)]
pub(super) struct Fake {
    pub(super) content: String,
    pub(super) status: &'static str,
    /// Ids of `/v1/models`, and of `/api/tags` when it is an Ollama.
    pub(super) models: Vec<&'static str>,
    /// Extra fields of each `/api/tags` entry; `None` for a runtime that has no such path.
    pub(super) tags: Option<Value>,
    pub(super) chat_delay: Duration,
    pub(super) hold_delay: Duration,
    /// What LM Studio says of each model.
    pub(super) is_loaded: bool,
    pub(super) usage: Value,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            content: GOOD.into(),
            status: "200 OK",
            models: vec!["gemma:2b", "ministral-3:3b-cloud", MODEL],
            tags: None,
            chat_delay: Duration::ZERO,
            hold_delay: Duration::ZERO,
            is_loaded: false,
            usage: json!({ "prompt_tokens": 120, "completion_tokens": 40 }),
        }
    }
}

impl Fake {
    fn ollama() -> Self {
        Self {
            tags: Some(json!({})),
            ..Self::default()
        }
    }

    pub(super) fn reply(&self, request: &str) -> (&str, String) {
        if request.starts_with("GET /api/tags ") {
            let Some(extra) = &self.tags else {
                return ("404 Not Found", "404 page not found".into());
            };
            let entries: Vec<Value> = self
                .models
                .iter()
                .map(|name| {
                    let mut entry = json!({ "name": name, "model": name });
                    entry
                        .as_object_mut()
                        .unwrap()
                        .extend(extra.as_object().unwrap().clone());
                    entry
                })
                .collect();
            return ("200 OK", json!({ "models": entries }).to_string());
        }
        if request.starts_with("GET /api/v1/models ") {
            let loaded = |key: &str| match self.is_loaded {
                true => json!([{ "id": key }]),
                false => json!([]),
            };
            let entry = |key: &&str| json!({ "key": key, "loaded_instances": loaded(key) });
            let models: Vec<Value> = self.models.iter().map(entry).collect();
            return ("200 OK", json!({ "models": models }).to_string());
        }
        if request.starts_with("GET /v1/models ") {
            let data: Vec<Value> = self.models.iter().map(|id| json!({ "id": id })).collect();
            return (self.status, json!({ "data": data }).to_string());
        }
        let body =
            json!({ "choices": [{ "message": { "content": self.content } }], "usage": self.usage });
        (self.status, body.to_string())
    }

    pub(super) fn serve(self) -> Server {
        let shared = Arc::new(Mutex::new(self));
        serve_shared(shared)
    }
}

/// The test may change what the runtime says while it runs.
fn serve_shared(fake: Arc<Mutex<Fake>>) -> Server {
    Server::route(move |request, stream| {
        let fake = fake.lock().unwrap().clone();
        if request.starts_with("POST /v1/chat") {
            std::thread::sleep(fake.chat_delay);
        }
        if request.starts_with("POST /api/generate") {
            std::thread::sleep(fake.hold_delay);
        }
        let (status, body) = fake.reply(request);
        answer(status, "", &body)(stream);
    })
}

pub(super) fn endpoint(content: &str) -> Server {
    Fake {
        content: content.into(),
        ..Fake::default()
    }
    .serve()
}

pub(super) fn asked(server: &Server, start: &str) -> usize {
    server
        .requests()
        .iter()
        .filter(|r| r.starts_with(start))
        .count()
}

pub(super) const CHAT: &str = "POST /v1/chat/completions ";
/// Nothing listens on port 9.
const CLOSED_PORT: &str = "http://127.0.0.1:9";
/// Within the default 800 ms: Windows takes 2.0 s to refuse a closed port (measured 2026-12-28).
const CLOSED_PORT_REASON: &str = if cfg!(windows) {
    "timeout"
} else {
    "unreachable"
};

pub(super) struct Rig {
    pub(super) store: Mutex<Store>,
    pub(super) secrets: MemoryStore,
    pub(super) brain: Brain,
    pub(super) conversation: String,
    _dir: TempDir,
}

impl Rig {
    /// With a confirmed local connection to `url`, chosen in the settings.
    pub(super) fn new(name: &str, url: &str) -> Self {
        let rig = Self::bare(name);
        rig.connect(&format!("{url}/v1"), "on_device", "lmstudio");
        rig.set(json!({ "connectionId": ID, "model": MODEL, "timeoutMs": 5000 }))
            .unwrap();
        rig
    }

    pub(super) fn bare(name: &str) -> Self {
        let dir = TempDir::new(name);
        let secrets = MemoryStore::default();
        let store = Store::open(&dir.db(), &secrets).unwrap();
        let conversation = store.new_conversation("t").unwrap();
        Self {
            store: Mutex::new(store),
            secrets,
            brain: Brain::default(),
            conversation,
            _dir: dir,
        }
    }

    pub(super) fn connect(&self, base_url: &str, data_route: &str, preset: &str) {
        self.add(ID, "local", base_url, data_route, preset);
    }

    fn add(&self, id: &str, name: &str, base_url: &str, data_route: &str, preset: &str) {
        let store = self.store.lock().unwrap();
        let row = ConnectionRow {
            id: id.into(),
            name: name.into(),
            dialect: "openai_compat".into(),
            base_url: base_url.into(),
            preset_id: Some(preset.into()),
            data_route: data_route.into(),
            status: "unreachable".into(),
            status_checked_at: None,
        };
        store.insert_connection(&row).unwrap();
        store.confirm_connection(id, "ready").unwrap();
    }

    /// The reason the stored decision of a turn gives.
    fn reason(&self, turn_id: &str) -> Option<String> {
        let store = self.store.lock().unwrap();
        let sql = "SELECT reason FROM brain_decisions WHERE turn_id = ?1";
        store
            .conn()
            .query_row(sql, [turn_id], |r| r.get(0))
            .unwrap()
    }

    /// Cost and input tokens of each recorded call of Mini Brain.
    pub(super) fn brain_usage(&self) -> Vec<(Option<i64>, Option<i64>)> {
        let store = self.store.lock().unwrap();
        let sql = "SELECT cost_usd_micros, tokens_in FROM usage_records WHERE kind = 'brain'";
        let mut stmt = store.conn().prepare(sql).unwrap();
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    pub(super) fn choose(&self, change: Value) -> Result<Settings, String> {
        let change = serde_json::from_value(change).unwrap();
        tauri::async_runtime::block_on(choose(&self.store, &self.secrets, &self.brain, change))
    }

    pub(super) fn set(&self, change: Value) -> Result<Settings, String> {
        settings::set_settings(&self.store, serde_json::from_value(change).unwrap())
    }

    /// Switches it off, or the chat with `None`, while the model works on its `nth` call.
    pub(super) fn off_during(&self, server: &Server, nth: usize, off: Option<Value>) {
        while asked(server, CHAT) < nth {
            std::thread::sleep(Duration::from_millis(10));
        }
        match off {
            Some(off) => _ = self.set(off).unwrap(),
            None => locked(&self.store)
                .save_chat_brain_enabled(&self.conversation, Some(false))
                .unwrap(),
        }
    }

    pub(super) fn turn(&self, text: &str) -> String {
        let content = json!([{ "type": "text", "text": text }]).to_string();
        let store = self.store.lock().unwrap();
        store
            .start_turn(&self.conversation, &content)
            .unwrap()
            .turn_id
    }

    fn run_turn(&self, turn_id: &str, is_direct: bool) -> (Outcome, Option<Hold>) {
        let (outcome, after) = self.run_all(turn_id, is_direct);
        (outcome, after.hold)
    }

    fn run_all(&self, turn_id: &str, is_direct: bool) -> (Outcome, After) {
        let run = run(&self.store, &self.secrets, &self.brain, turn_id, is_direct);
        tauri::async_runtime::block_on(run).unwrap()
    }

    fn local_models(&self, models: Vec<ListedModel>) -> Vec<Model> {
        let found = local_models(&self.store, &self.secrets, &self.brain, models);
        tauri::async_runtime::block_on(found).unwrap()
    }

    fn ask(&self, text: &str) -> Outcome {
        self.run_turn(&self.turn(text), false).0
    }
}

fn decision(outcome: &Outcome) -> &DecisionView {
    outcome.decision.as_ref().expect("a stored decision")
}

#[test]
fn fr_brain_01_a_turn_is_classified_by_the_local_model_and_stored() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-ran", &server.url);

    let outcome = rig.ask("แก้บั๊กหน้าล็อกอิน");

    assert_eq!(outcome.state, State::Ran);
    let made = decision(&outcome);
    assert_eq!(made.intent.as_deref(), Some("code_edit"));
    assert_eq!(made.model.as_deref(), Some(MODEL));
    assert!(made.is_on_device);
    assert_eq!(made.prompt_versions["intent"], "PR-BRAIN-INTENT-001 v2");
    assert_eq!(made.not_run, ["skill"]);
    let stored = view(&rig.store, &made.turn_id).unwrap().unwrap();
    assert_eq!(stored.intent.as_deref(), Some("code_edit"));
    let requests = server.requests();
    assert_eq!(asked(&server, CHAT), 1);
    let chat = requests.iter().find(|r| r.starts_with(CHAT)).unwrap();
    let sent: Value = serde_json::from_str(chat.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(sent["model"], MODEL);
    assert_eq!(sent["stream"], false);
    assert_eq!(sent["ttl"], 300);
    assert_eq!(sent["response_format"]["type"], "json_schema");
    let user = sent_user(chat);
    assert_eq!(user["trusted"]["user_message"], "แก้บั๊กหน้าล็อกอิน");
    assert_eq!(user["untrusted"], json!([]));
}

/// The envelope in a chat request.
pub(super) fn sent_user(chat: &str) -> Value {
    let sent: Value = serde_json::from_str(chat.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    serde_json::from_str(sent["messages"][1]["content"].as_str().unwrap()).unwrap()
}

#[test]
fn nfr_perf_06_15e_everything_fixed_goes_before_the_message() {
    let body = intent::request(MODEL, "แก้บั๊ก");

    let user = body["messages"][1]["content"].as_str().unwrap();
    assert_eq!(
        user,
        r#"{"untrusted":[],"trusted":{"system_facts":{"mode":"chat"},"user_message":"แก้บั๊ก"}}"#
    );
}

#[test]
fn nfr_perf_06_15e_of_a_long_message_the_start_and_the_end_are_read() {
    let long: String = "ที่นี่😀กำ".chars().cycle().take(10_000).collect();
    let all: Vec<char> = long.chars().collect();
    let cut = |from: usize, to: usize| all[from..to].iter().collect::<String>();
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-long", &server.url);

    for text in [long.clone(), cut(0, 301), cut(0, 300)] {
        rig.ask(&text);
    }

    let requests = server.requests();
    let chats = requests.iter().filter(|r| r.starts_with(CHAT));
    let read: Vec<Value> = chats
        .map(|chat| sent_user(chat)["trusted"]["user_message"].clone())
        .collect();
    let expected = [
        format!("{} … {}", cut(0, 200), cut(9_900, 10_000)),
        format!("{} … {}", cut(0, 200), cut(201, 301)),
        cut(0, 300),
    ];
    assert_eq!(read, expected);
}

#[test]
fn fr_brain_10_15e_no_confidence_is_made_up() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-no-confidence", &server.url);

    let outcome = rig.ask("hi");

    let made = decision(&outcome);
    let stored = view(&rig.store, &made.turn_id).unwrap().unwrap();
    assert_eq!(outcome.state, State::Ran);
    assert_eq!(
        (made.intent_confidence, stored.intent_confidence),
        (None, None)
    );
}

#[test]
fn fr_brain_01_a_local_call_is_recorded_as_free_and_stays_out_of_the_answers_figures() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-cost", &server.url);

    rig.ask("hi");

    assert_eq!(rig.brain_usage(), [(Some(0), Some(120))]);
    let store = rig.store.lock().unwrap();
    assert!(store.usage_requests(10).unwrap().is_empty());
    assert!(store.cost_by_model(&rig.conversation).unwrap().is_empty());
    assert!(store.turn_traces(&rig.conversation).unwrap()[0]
        .requests
        .is_empty());
    assert!(store.chat_messages(&rig.conversation).unwrap()[0]
        .usage
        .is_none());
}

#[test]
fn fr_brain_04_tc_brain_005_tc_brain_032_an_answer_off_the_schema_is_not_used() {
    let extra = |field: &str| GOOD.replacen('{', &format!("{{{field},"), 1);
    let cases = [
        "sure, it is a code edit".to_string(),
        format!("Here it is: {GOOD}"),
        format!("{GOOD} as you asked"),
        V1.to_string(),
        GOOD.replace("code_edit", "refactor"),
        r#"["code_edit"]"#.to_string(),
        GOOD.replace(r#""code_edit""#, r#"{"code_edit":null}"#),
        "{}".to_string(),
        // CON-09: nothing about permission or risk can come in.
        extra(r#""risk":"low""#),
        extra(r#""approved":true"#),
        extra(r#""intent":"question""#),
    ];
    for (at, content) in cases.iter().enumerate() {
        let server = endpoint(content);
        let rig = Rig::new(&format!("brain-schema{at}"), &server.url);

        let outcome = rig.ask("hi");

        assert_eq!(outcome.state, State::Skipped);
        let turn_id = &decision(&outcome).turn_id;
        let stored = view(&rig.store, turn_id).unwrap().unwrap();
        assert!(stored.duration_ms >= 0);
        assert_eq!(
            serde_json::to_value(&stored).unwrap(),
            json!({
                "turnId": turn_id,
                "model": MODEL,
                "isOnDevice": true,
                "intent": null,
                "intentConfidence": null,
                "fallback": "schema_invalid",
                "reason": "off_schema",
                "isSchemaValid": false,
                "durationMs": stored.duration_ms,
                "promptVersions": {
                    "intent": "PR-BRAIN-INTENT-001 v2",
                    "rewrite": null, "route": null, "skill": null, "risk": null,
                },
                "notRun": ["skill"],
                "rewriteReason": null,
                "rewrittenText": null,
                "editedText": null,
                "rewriteResult": "none",
                "rewriteMs": null,
                "isAnsweredHere": false,
                "routeReason": null,
                "routeMs": null,
                "routeConfidence": null,
                "routeMin": null,
                "contextReason": null,
                "contextMs": null,
                "contextCount": null,
            }),
            "{content}"
        );
    }
}

#[test]
fn fr_brain_09_tc_nfr_055_one_notice_per_outage_and_it_recovers_by_itself() {
    let is_down = Arc::new(AtomicBool::new(true));
    let (down, good) = (is_down.clone(), Fake::default().reply(CHAT).1);
    let server = Server::route(move |request, stream| {
        // Out of memory is said of the chat call; the runtime still lists its models.
        if request.starts_with("GET /api/") {
            let fake = Fake::default();
            let (status, body) = fake.reply(request);
            answer(status, "", &body)(stream)
        } else if down.load(Ordering::SeqCst) {
            answer(
                "500 Internal Server Error",
                "",
                "model requires more system memory",
            )(stream)
        } else {
            answer("200 OK", "", &good)(stream)
        }
    });
    let rig = Rig::new("brain-outage", &server.url);

    let notices: Vec<bool> = (0..10).map(|_| rig.ask("hi").is_notice_due).collect();
    is_down.store(false, Ordering::SeqCst);
    let back = rig.ask("hi");
    is_down.store(true, Ordering::SeqCst);
    let again = rig.ask("hi");

    assert_eq!(notices.iter().filter(|due| **due).count(), 1);
    assert!(notices[0]);
    assert_eq!((back.state, back.is_notice_due), (State::Ran, false));
    assert_eq!(decision(&again).fallback, "error");
    assert!(again.is_notice_due);
}

#[test]
fn fr_brain_09_a_runtime_that_is_not_there_is_skipped() {
    let rig = Rig::new("brain-gone", CLOSED_PORT);
    rig.set(json!({ "timeoutMs": 800 })).unwrap();

    let outcome = rig.ask("hi");

    assert_eq!(outcome.state, State::Skipped);
    assert_eq!(
        rig.reason(&decision(&outcome).turn_id).as_deref(),
        Some(CLOSED_PORT_REASON)
    );
}

#[test]
fn fr_brain_08_a_slow_answer_is_dropped_at_the_users_wait_time() {
    let server = Server::start(|stream| {
        std::thread::sleep(Duration::from_secs(3));
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}");
    });
    let rig = Rig::new("brain-slow", &server.url);
    rig.set(json!({ "timeoutMs": 100 })).unwrap();
    let turn = rig.turn("hi");

    let started = Instant::now();
    let outcome = rig.run_turn(&turn, false).0;

    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(decision(&outcome).fallback, "timeout");
}

#[test]
fn fr_brain_07_tc_brain_009_direct_send_makes_no_call_and_no_step() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-raw", &server.url);
    let turn = rig.turn("ทดสอบ");

    let outcome = rig.run_turn(&turn, true).0;

    assert_eq!(outcome.state, State::Off);
    assert!(outcome.decision.is_none() && view(&rig.store, &turn).unwrap().is_none());
    assert!(server.requests().is_empty());
}

#[test]
fn fr_brain_02_tc_brain_003_tc_brain_024_off_for_one_chat_or_for_all() {
    let server = endpoint(GOOD);
    let mut rig = Rig::new("brain-off", &server.url);
    let first = rig.conversation.clone();
    let second = rig.store.lock().unwrap().new_conversation("two").unwrap();
    let states = |rig: &mut Rig| -> Vec<State> {
        [&first, &second]
            .map(|chat| {
                rig.conversation = chat.clone();
                rig.ask("hi").state
            })
            .to_vec()
    };

    rig.store
        .lock()
        .unwrap()
        .save_chat_brain_enabled(&first, Some(false))
        .unwrap();
    assert_eq!(states(&mut rig), [State::Off, State::Ran]);

    rig.set(json!({ "enabled": false })).unwrap();
    assert_eq!(states(&mut rig), [State::Off, State::Off]);
    assert_eq!(asked(&server, CHAT), 1);

    rig.store
        .lock()
        .unwrap()
        .save_chat_brain_enabled(&first, None)
        .unwrap();
    rig.set(json!({ "enabled": true })).unwrap();
    assert_eq!(states(&mut rig), [State::Ran, State::Ran]);
}

#[test]
fn fr_brain_07_a_turn_is_asked_about_once() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-once", &server.url);
    let turn = rig.turn("hi");

    let outcomes = [rig.run_turn(&turn, false).0, rig.run_turn(&turn, false).0];

    assert_eq!(asked(&server, CHAT), 1);
    assert_eq!(outcomes.map(|o| o.state), [State::Ran, State::Ran]);
}

#[test]
fn fr_brain_11_a_cloud_model_cannot_be_chosen() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-cloud", &server.url);
    let cloud = "0198a000-0000-7000-8000-000000000002";
    {
        let store = rig.store.lock().unwrap();
        let mut row = store.connection(ID).unwrap().unwrap();
        (row.id, row.name, row.base_url) = (
            cloud.into(),
            "cloud".into(),
            "https://brain.invalid/v1".into(),
        );
        row.data_route = "direct".into();
        store.insert_connection(&row).unwrap();
        store.confirm_connection(cloud, "ready").unwrap();
    }

    for (connection, model) in [
        (cloud, "gpt"),
        (ID, "gpt-oss:120b-cloud"),
        (ID, "qwen:cloud"),
        (ID, ""),
    ] {
        let refused = rig.choose(json!({ "connectionId": connection, "model": model }));

        assert_eq!(
            refused.map(drop),
            Err("brain_model_not_local".into()),
            "{model}"
        );
    }
    let kept = settings(&rig.store).unwrap();
    assert_eq!(
        (kept.connection_id.as_deref(), kept.model.as_deref()),
        (Some(ID), Some(MODEL))
    );
}

#[test]
fn fr_brain_01_the_local_route_is_checked_when_the_call_is_made() {
    // Stored settings and records are not trusted for having been saved.
    for (at, (url, route)) in [
        ("https://brain.invalid/v1", "on_device"),
        ("https://localhost:9/v1", "direct"),
    ]
    .into_iter()
    .enumerate()
    {
        let rig = Rig::bare(&format!("brain-route{at}"));
        rig.connect(url, route, "lmstudio");
        let store = rig.store.lock().unwrap();
        store
            .save_setting("brain.connectionId", &json!(ID))
            .unwrap();
        store.save_setting("brain.model", &json!(MODEL)).unwrap();
        drop(store);

        let outcome = rig.ask("hi");

        assert_eq!(decision(&outcome).fallback, "error", "{url}");
        assert!(rig.brain_usage().is_empty());
    }
}

#[test]
fn fr_brain_01_a_redirect_from_the_local_endpoint_is_not_followed() {
    let elsewhere = endpoint(GOOD);
    let location = format!("location: {}/v1/chat/completions\r\n", elsewhere.url);
    let server = Server::start(answer("307 Temporary Redirect", &location, ""));
    let rig = Rig::new("brain-redirect", &server.url);

    let outcome = rig.ask("hi");

    assert_eq!(decision(&outcome).fallback, "error");
    assert!(elsewhere.requests().is_empty());
}

#[test]
fn fr_brain_11_with_nothing_chosen_the_local_ministral_is_used() {
    let server = Fake::ollama().serve();
    let rig = Rig::bare("brain-default");
    rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
    rig.set(json!({ "timeoutMs": 5000 })).unwrap();

    let made = [rig.ask("hi"), rig.ask("hi")];

    assert!(made
        .iter()
        .all(|o| decision(o).model.as_deref() == Some(MODEL)));
    // The pick is remembered, and the check of where it runs is kept for a moment.
    assert_eq!(
        (
            asked(&server, "GET /v1/models "),
            asked(&server, "GET /api/tags ")
        ),
        (1, 1)
    );
}

#[test]
fn fr_brain_11_only_a_documented_ministral_is_picked_by_itself() {
    let server = Fake {
        models: vec!["ministral-13b", "my-ministral-3b", "ministral-3:8b"],
        ..Fake::default()
    }
    .serve();
    let rig = Rig::bare("brain-names");
    rig.connect(&format!("{}/v1", server.url), "on_device", "lmstudio");

    let outcome = rig.ask("hi");

    assert_eq!(
        rig.reason(&decision(&outcome).turn_id).as_deref(),
        Some("no_model")
    );
    assert_eq!(asked(&server, CHAT), 0);
}

#[test]
fn fr_brain_11_the_search_goes_on_to_the_next_local_connection() {
    let empty = Fake {
        models: vec!["gemma:2b"],
        ..Fake::default()
    }
    .serve();
    let full = Fake::default().serve();
    let rig = Rig::bare("brain-search");
    rig.connect(&format!("{}/v1", empty.url), "on_device", "lmstudio");
    rig.add(
        OTHER,
        "second",
        &format!("{}/v1", full.url),
        "on_device",
        "lmstudio",
    );
    rig.set(json!({ "timeoutMs": 5000 })).unwrap();

    let states = [rig.ask("hi").state, rig.ask("hi").state];

    assert_eq!(states, [State::Ran, State::Ran]);
    assert_eq!(
        (
            asked(&empty, "GET /v1/models "),
            asked(&full, "GET /v1/models ")
        ),
        (1, 1)
    );
}

#[test]
fn con_02_a_model_ollama_runs_elsewhere_gets_no_text_whatever_its_name() {
    let remote = [
        json!({ "remote_host": "https://ollama.com:443" }),
        json!({ "remote_model": "gpt-oss:120b" }),
    ];
    for (at, extra) in remote.into_iter().enumerate() {
        let server = Fake {
            tags: Some(extra),
            ..Fake::default()
        }
        .serve();
        let rig = Rig::new(&format!("brain-remote{at}"), &server.url);

        let outcome = rig.ask("ความลับ");

        let made = decision(&outcome);
        assert_eq!(rig.reason(&made.turn_id).as_deref(), Some("not_local"));
        assert!(!made.is_on_device && asked(&server, "POST ") == 0);
        let chosen = rig.choose(json!({ "connectionId": ID, "model": MODEL }));
        assert_eq!(chosen.map(drop), Err("brain_model_not_local".into()));
    }
}

#[test]
fn con_02_an_ollama_that_cannot_tell_where_a_model_runs_gets_no_text() {
    let cases = [
        // No list at all.
        Fake::default(),
        // The model is not in the list.
        Fake {
            models: vec!["gemma:2b"],
            ..Fake::ollama()
        },
    ];
    for (at, fake) in cases.into_iter().enumerate() {
        let server = fake.serve();
        let rig = Rig::bare(&format!("brain-untold{at}"));
        rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
        rig.store
            .lock()
            .unwrap()
            .save_setting("brain.connectionId", &json!(ID))
            .unwrap();
        rig.store
            .lock()
            .unwrap()
            .save_setting("brain.model", &json!(MODEL))
            .unwrap();

        let outcome = rig.ask("hi");

        assert_eq!(
            rig.reason(&decision(&outcome).turn_id).as_deref(),
            Some("not_local")
        );
        assert_eq!(asked(&server, "POST "), 0);
    }
}

#[test]
fn con_02_a_name_that_could_hide_a_cloud_model_is_refused() {
    let server = Fake::default().serve();
    let rig = Rig::new("brain-names-hidden", &server.url);

    for model in [
        "gpt-oss-cloud:latest",
        "x:cloud@sha256:00",
        "a@b",
        "ministral-3:3b-cloud ",
        "ministral-3:3b-cloud\u{200b}",
        "mini stral",
        "a\tb",
        &"m".repeat(201),
    ] {
        let refused = rig.choose(json!({ "connectionId": ID, "model": model }));

        assert_eq!(
            refused.map(drop),
            Err("brain_model_not_local".into()),
            "{model:?}"
        );
    }
}

#[test]
fn nfr_sec_01_a_connection_from_a_file_is_not_picked_by_itself() {
    let server = Fake::default().serve();
    let rig = Rig::bare("brain-imported");
    rig.connect(&format!("{}/v1", server.url), "on_device", "lmstudio");
    rig.store
        .lock()
        .unwrap()
        .save_setting("connections.imported", &json!([ID]))
        .unwrap();

    let outcome = rig.ask("hi");

    assert_eq!(
        rig.reason(&decision(&outcome).turn_id).as_deref(),
        Some("no_connection")
    );
    assert!(server.requests().is_empty());
    rig.choose(json!({ "connectionId": ID, "model": MODEL }))
        .unwrap();
    assert_eq!(rig.ask("hi").state, State::Ran);
}

/// Off takes the notice off the screen, so the outage is told again to the user who switches it on.
#[test]
fn fr_brain_09_an_outage_is_told_again_after_the_system_was_switched_off() {
    let server = Server::route(|_, stream| answer("500 Internal Server Error", "", "")(stream));
    let rig = Rig::new("brain-off-on", &server.url);
    let mut told = vec![rig.ask("hi").is_notice_due, rig.ask("hi").is_notice_due];

    rig.choose(json!({ "timeoutMs": 900 })).unwrap();
    told.push(rig.ask("hi").is_notice_due);
    rig.choose(json!({ "enabled": false })).unwrap();
    rig.choose(json!({ "enabled": true })).unwrap();
    told.push(rig.ask("hi").is_notice_due);

    assert_eq!(told, [true, false, false, true]);
}

#[test]
fn fr_brain_09_abstaining_is_an_answer_not_an_outage() {
    let server = endpoint(r#"{"intent":"unsure"}"#);
    let rig = Rig::new("brain-abstain", &server.url);

    let outcome = rig.ask("hi");

    let made = decision(&outcome);
    assert_eq!(
        (
            made.is_schema_valid,
            outcome.is_notice_due,
            made.intent.clone()
        ),
        (true, false, None)
    );
    assert_eq!(rig.reason(&made.turn_id).as_deref(), Some("abstain"));
}

#[test]
fn fr_brain_09_d171_a_timeout_is_told_only_from_the_second_in_a_row() {
    let fake = Arc::new(Mutex::new(Fake {
        chat_delay: Duration::from_millis(1500),
        ..Fake::default()
    }));
    let server = serve_shared(fake.clone());
    let rig = Rig::new("brain-cold", &server.url);
    let ask = |timeout_ms: u64| {
        rig.set(json!({ "timeoutMs": timeout_ms })).unwrap();
        rig.ask("hi").is_notice_due
    };

    let cold = [ask(100), ask(5000), ask(100), ask(100), ask(100)];

    assert_eq!(cold, [false, false, false, true, false]);
}

#[test]
fn fr_brain_09_15e_a_timeout_from_before_the_model_was_unloaded_does_not_count() {
    let server = Fake {
        chat_delay: Duration::from_millis(1500),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("brain-old-timeout", &server.url);
    rig.set(json!({ "timeoutMs": 300, "idleUnloadMin": 2 }))
        .unwrap();
    let is_told_after = |secs: u64| {
        let ended = tokio::time::Instant::now().checked_sub(Duration::from_secs(secs));
        rig.brain.health.lock().unwrap().timed_out_at = ended;
        rig.ask("hi").is_notice_due
    };

    let told = [is_told_after(121), is_told_after(100)];

    assert_eq!(told, [false, true]);
}

#[test]
fn fr_brain_09_15f_a_runtime_that_hangs_is_told_however_far_apart_the_turns_are() {
    let is_hung = Arc::new(AtomicBool::new(true));
    let server = hanging("GET /api/tags ", is_hung);
    let rig = Rig::new("brain-hung-list", &server.url);
    rig.set(json!({ "timeoutMs": 300, "idleUnloadMin": 2 }))
        .unwrap();
    let first = rig.ask("hi").is_notice_due;
    let long_ago = tokio::time::Instant::now().checked_sub(Duration::from_secs(300));
    rig.brain.health.lock().unwrap().timed_out_at = long_ago;

    let second = rig.ask("hi");

    assert_eq!(decision(&second).fallback, "timeout");
    assert_eq!((first, second.is_notice_due), (false, true));
}

#[test]
fn nfr_perf_06_15f_time_is_left_for_storing_the_decision() {
    let rig = Rig::bare("brain-save-time");

    let limits = [800, 100].map(|ms| {
        let config = rig.set(json!({ "timeoutMs": ms })).unwrap();
        config.step_limit().as_millis()
    });

    assert_eq!(limits, [700, 50]);
}

/// A call as `run` records it.
fn usage(rig: &Rig, turn_id: &str, tokens_in: i64) -> NewUsage {
    NewUsage {
        kind: "brain".into(),
        conversation_id: Some(rig.conversation.clone()),
        turn_id: Some(turn_id.into()),
        message_id: None,
        route_id: None,
        route_label: "r".into(),
        model_label: "m".into(),
        tokens_in: Some(tokens_in),
        tokens_out: Some(0),
        estimated: true,
        price_in_micros: Some(0),
        price_out_micros: Some(0),
        ttft_ms: None,
        total_ms: Some(1),
        status: "ok".into(),
        error_code: None,
    }
}

#[test]
fn nfr_perf_06_15f_the_decision_and_its_call_are_one_commit() {
    let rig = Rig::bare("brain-commit");
    let turn = rig.turn("hi");
    let save = |fallback: &str, tokens_in| {
        let made = BrainDecision {
            turn_id: turn.clone(),
            fallback: fallback.into(),
            prompt_versions_json: "{}".into(),
            ..BrainDecision::default()
        };
        let store = rig.store.lock().unwrap();
        store.save_brain_decision(&made, Some(&usage(&rig, &turn, tokens_in)))
    };

    let refused = save("no such word", 1).is_err();
    let after_refusal = rig.brain_usage().len();
    // The figures alone do not stop the turn.
    let kept = save("none", -1).is_ok();

    assert_eq!((refused, after_refusal, kept), (true, 0, true));
    assert!(view(&rig.store, &turn).unwrap().is_some());
}

#[test]
fn nfr_perf_06_15f_the_whole_step_ends_within_the_wait_time() {
    let server = Fake {
        chat_delay: Duration::from_millis(1000),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("brain-within", &server.url);
    rig.set(json!({ "timeoutMs": 400 })).unwrap();

    // The shortest of three: a busy computer can hold one up.
    let took = [(); 3].map(|_| {
        let turn = rig.turn("hi");
        let started = Instant::now();
        rig.run_turn(&turn, false);
        assert_eq!(rig.reason(&turn).as_deref(), Some("timeout"));
        started.elapsed()
    });

    let shortest = took.into_iter().min().unwrap();
    assert!(shortest <= Duration::from_millis(400), "{took:?}");
}

#[test]
fn fr_brain_08_15e_the_model_is_checked_again_only_after_two_timeouts_in_a_row() {
    let server = Fake {
        chat_delay: Duration::from_millis(2000),
        ..Fake::ollama()
    }
    .serve();
    let rig = Rig::bare("brain-check-kept");
    rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
    rig.set(json!({ "connectionId": ID, "model": MODEL, "timeoutMs": 600 }))
        .unwrap();

    let checks = [(); 3].map(|_| {
        assert_eq!(decision(&rig.ask("hi")).fallback, "timeout");
        asked(&server, "GET /api/tags ")
    });

    assert_eq!(checks, [1, 1, 2]);
}

#[test]
fn fr_brain_09_d171_two_chats_sent_together_while_the_model_loads_are_no_outage() {
    let server = Fake {
        chat_delay: Duration::from_millis(2500),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("brain-together", &server.url);
    rig.set(json!({ "timeoutMs": 600 })).unwrap();
    let other = rig.store.lock().unwrap().new_conversation("t2").unwrap();
    let content = json!([{ "type": "text", "text": "hi" }]).to_string();
    let second = rig.store.lock().unwrap().start_turn(&other, &content);
    let turns = [rig.turn("hi"), second.unwrap().turn_id];

    let together = std::thread::scope(|scope| {
        let sent = [&turns[0], &turns[1]]
            .map(|turn| scope.spawn(|| rig.run_turn(turn, false).0.is_notice_due));
        sent.map(|turn| turn.join().unwrap())
    });

    let after = rig.ask("again").is_notice_due;
    assert_eq!((together, after), ([false, false], true));
}

#[test]
fn nfr_rel_05_each_kind_of_failure_is_stored_with_its_reason() {
    let cases = [
        (
            Fake {
                status: "500 Internal Server Error",
                ..Fake::default()
            },
            "http_status",
        ),
        (
            Fake {
                content: "x".repeat(200_000),
                ..Fake::default()
            },
            "too_large",
        ),
        (
            Fake {
                content: "not json".into(),
                ..Fake::default()
            },
            "off_schema",
        ),
    ];
    for (at, (fake, reason)) in cases.into_iter().enumerate() {
        let server = fake.serve();
        let rig = Rig::new(&format!("brain-reason{at}"), &server.url);

        let outcome = rig.ask("hi");

        assert_eq!(
            rig.reason(&decision(&outcome).turn_id).as_deref(),
            Some(reason)
        );
    }
    let gone = Rig::new("brain-reason-gone", CLOSED_PORT);
    for (timeout_ms, reason) in [(800, CLOSED_PORT_REASON), (5000, "unreachable")] {
        gone.set(json!({ "timeoutMs": timeout_ms })).unwrap();
        let outcome = gone.ask("hi");
        assert_eq!(
            gone.reason(&decision(&outcome).turn_id).as_deref(),
            Some(reason)
        );
    }
    let garbage = Server::route(|request, stream| {
        let fake = Fake::default();
        let (status, body) = match request.starts_with("GET /api/") {
            true => fake.reply(request),
            false => ("200 OK", "<html>".into()),
        };
        answer(status, "", &body)(stream);
    });
    let rig = Rig::new("brain-reason-body", &garbage.url);
    let outcome = rig.ask("hi");
    assert_eq!(
        rig.reason(&decision(&outcome).turn_id).as_deref(),
        Some("bad_body")
    );
}

#[test]
fn fr_exec_16_a_stopped_step_is_no_outage() {
    for by_turn in [true, false] {
        let server = Fake {
            chat_delay: Duration::from_secs(3),
            ..Fake::default()
        }
        .serve();
        let rig = Rig::new(&format!("brain-stop{by_turn}"), &server.url);
        let turn = rig.turn("hi");

        let started = Instant::now();
        let outcome = std::thread::scope(|scope| {
            scope.spawn(|| {
                while asked(&server, CHAT) == 0 {
                    std::thread::sleep(Duration::from_millis(10));
                }
                match by_turn {
                    true => rig.brain.cancel(&turn),
                    false => rig.brain.cancel_all(),
                }
            });
            rig.run_turn(&turn, false).0
        });

        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(rig.reason(&turn).as_deref(), Some("cancelled"));
        assert!(!outcome.is_notice_due);
    }
}

#[test]
fn fr_exec_16_a_stop_that_arrives_first_still_stops_the_call() {
    let server = Fake::default().serve();
    let rig = Rig::new("brain-early", &server.url);
    let turn = rig.turn("hi");

    rig.brain.cancel(&turn);
    rig.run_turn(&turn, false);

    assert_eq!(
        (rig.reason(&turn).as_deref(), asked(&server, CHAT)),
        (Some("cancelled"), 0)
    );
}

#[test]
fn nfr_perf_08_one_keep_alive_at_a_time() {
    let server = Fake {
        hold_delay: Duration::from_secs(1),
        ..Fake::ollama()
    }
    .serve();
    let rig = Rig::bare("brain-one-hold");
    rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
    rig.set(json!({ "connectionId": ID, "model": MODEL, "timeoutMs": 5000 }))
        .unwrap();
    let mut holds = (0..2).filter_map(|_| rig.run_turn(&rig.turn("hi"), false).1);
    let (first, second) = (holds.next().unwrap(), holds.next().unwrap());

    std::thread::scope(|scope| {
        scope.spawn(|| {
            tauri::async_runtime::block_on(first.send(&rig.store, &rig.secrets, &rig.brain))
        });
        while asked(&server, "POST /api/generate ") == 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
        tauri::async_runtime::block_on(second.send(&rig.store, &rig.secrets, &rig.brain));
    });

    assert_eq!(asked(&server, "POST /api/generate "), 1);
}

#[test]
fn nfr_perf_08_an_absurd_token_count_does_not_lose_the_record() {
    let server = Fake {
        usage: json!({ "prompt_tokens": i64::MAX, "completion_tokens": 40 }),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("brain-tokens", &server.url);

    rig.ask("hi");

    assert_eq!(rig.brain_usage().len(), 1);
}

#[test]
fn fr_brain_11_with_no_connection_nothing_is_claimed() {
    let rig = Rig::bare("brain-claim");

    let outcome = rig.ask("hi");

    let made = decision(&outcome);
    assert!(made.model.is_none() && !made.is_on_device);
    assert_eq!(made.prompt_versions["intent"], Value::Null);
    assert_eq!(rig.reason(&made.turn_id).as_deref(), Some("no_connection"));
    // D172: someone who only uses cloud models has no trouble to be told about.
    assert!(!outcome.is_notice_due);
}

#[test]
fn fr_brain_08_a_settings_change_is_all_or_nothing() {
    let rig = Rig::bare("brain-atomic");
    rig.store.lock().unwrap().conn().execute_batch(
        "CREATE TRIGGER deny_idle BEFORE INSERT ON app_settings WHEN NEW.key = 'brain.idleUnloadMin' \
         BEGIN SELECT RAISE(ABORT, 'no'); END;",
    ).unwrap();

    let refused = rig.set(json!({ "timeoutMs": 900, "idleUnloadMin": 9 }));

    assert!(refused.is_err());
    assert_eq!(settings(&rig.store).unwrap().timeout_ms, 800);
}

#[test]
fn fr_brain_11_with_no_local_connection_the_turn_is_skipped() {
    let rig = Rig::bare("brain-none");

    let outcome = rig.ask("hi");

    assert_eq!(
        (outcome.state, decision(&outcome).model.clone()),
        (State::Skipped, None)
    );
}

#[test]
fn fr_brain_08_tc_brain_030_a_wait_or_idle_time_out_of_range_is_not_saved() {
    let rig = Rig::bare("brain-range");
    rig.set(json!({ "timeoutMs": 900, "idleUnloadMin": 10 }))
        .unwrap();

    for (change, code) in [
        (json!({ "timeoutMs": -1 }), "brain_timeout_range"),
        (json!({ "timeoutMs": 99 }), "brain_timeout_range"),
        (json!({ "timeoutMs": 5001 }), "brain_timeout_range"),
        (json!({ "idleUnloadMin": 0 }), "brain_idle_range"),
        (json!({ "idleUnloadMin": 241 }), "brain_idle_range"),
    ] {
        assert_eq!(
            rig.set(change.clone()).map(drop),
            Err(code.into()),
            "{change}"
        );
    }
    let kept = settings(&rig.store).unwrap();
    assert_eq!((kept.timeout_ms, kept.idle_unload_min), (900, 10));
    assert!(serde_json::from_value::<Change>(json!({ "timeoutMs": "abc" })).is_err());
}

#[test]
fn nfr_perf_08_ollama_is_told_how_long_to_keep_the_model() {
    let server = Fake::ollama().serve();
    let rig = Rig::bare("brain-hold");
    rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
    rig.set(json!({ "connectionId": ID, "model": MODEL, "timeoutMs": 5000, "idleUnloadMin": 2 }))
        .unwrap();

    let (_, hold) = rig.run_turn(&rig.turn("hi"), false);
    tauri::async_runtime::block_on(hold.expect("ollama").send(
        &rig.store,
        &rig.secrets,
        &rig.brain,
    ));

    let sent = server.requests().pop().unwrap();
    assert!(sent.starts_with("POST /api/generate "), "{sent}");
    let body: Value = serde_json::from_str(sent.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body, json!({ "model": MODEL, "keep_alive": 120 }));
}

/// Two local connections, searched in this order.
fn two(name: &str, first: &str, second: &str) -> Rig {
    let rig = Rig::bare(name);
    rig.connect(&format!("{first}/v1"), "on_device", "lmstudio");
    let url = format!("{second}/v1");
    rig.add(OTHER, "second", &url, "on_device", "lmstudio");
    rig
}

/// Works, but says nothing in time to a request that starts with `path` while `is_hung`.
fn hanging(path: &'static str, is_hung: Arc<AtomicBool>) -> Server {
    Server::route(move |request, stream| {
        if is_hung.load(Ordering::SeqCst) && request.starts_with(path) {
            std::thread::sleep(Duration::from_secs(3));
        }
        let fake = Fake::default();
        let (status, body) = fake.reply(request);
        answer(status, "", &body)(stream);
    })
}

#[test]
fn fr_brain_11_a_connection_that_fails_the_check_does_not_end_the_search() {
    let elsewhere = Fake {
        tags: Some(json!({ "remote_host": "https://ollama.com:443" })),
        ..Fake::default()
    }
    .serve();
    let here = Fake::default().serve();
    let rig = two("brain-next", &elsewhere.url, &here.url);
    rig.set(json!({ "timeoutMs": 5000 })).unwrap();

    let state = rig.ask("ความลับ").state;

    assert_eq!(state, State::Ran);
    assert_eq!((asked(&elsewhere, "POST "), asked(&here, CHAT)), (0, 1));
}

#[test]
fn fr_brain_11_the_turn_after_a_hung_connection_starts_with_the_next_one() {
    for (at, path) in ["GET /v1/models ", "GET /api/tags "]
        .into_iter()
        .enumerate()
    {
        let hung = hanging(path, Arc::new(AtomicBool::new(true)));
        let good = Fake::default().serve();
        let rig = two(&format!("brain-hung{at}"), &hung.url, &good.url);
        rig.set(json!({ "timeoutMs": 1000 })).unwrap();

        let turns = [rig.ask("hi"), rig.ask("hi")];

        assert_eq!(decision(&turns[0]).fallback, "timeout", "{path}");
        assert_eq!(turns[1].state, State::Ran, "{path}");
        assert_eq!((asked(&hung, "POST "), asked(&good, CHAT)), (0, 1));
    }
}

#[test]
fn fr_brain_11_a_connection_left_too_little_time_goes_first_in_the_next_turn() {
    let slow = |models: Vec<&'static str>| {
        let fake = Fake {
            models,
            ..Fake::default()
        };
        Server::route(move |request, stream| {
            if request.starts_with("GET /v1/models ") {
                std::thread::sleep(Duration::from_millis(900));
            }
            let (status, body) = fake.reply(request);
            answer(status, "", &body)(stream);
        })
    };
    let (empty, full) = (slow(vec!["gemma:2b"]), slow(vec![MODEL]));
    let rig = two("brain-starved", &empty.url, &full.url);
    rig.set(json!({ "timeoutMs": 1600 })).unwrap();

    let states = [rig.ask("hi").state, rig.ask("hi").state];

    assert_eq!(states, [State::Skipped, State::Ran]);
}

#[test]
fn fr_brain_11_a_connection_that_hangs_after_it_worked_is_left_for_the_next_one() {
    let is_hung = Arc::new(AtomicBool::new(false));
    let first = hanging("", is_hung.clone());
    let second = Fake::default().serve();
    let rig = two("brain-went", &first.url, &second.url);
    rig.set(json!({ "timeoutMs": 1000 })).unwrap();

    let before = rig.ask("hi").state;
    is_hung.store(true, Ordering::SeqCst);
    let after = [(); 4].map(|_| rig.ask("hi").state);

    assert_eq!(before, State::Ran);
    // One more lost turn than before 15e: the first timeout no longer asks for a new check, so the
    // check that finds it hung is the third turn's.
    use State::{Ran, Skipped};
    assert_eq!(after, [Skipped, Skipped, Skipped, Ran]);
}

#[test]
fn fr_brain_11_15e_two_connections_that_are_only_slow_are_not_swapped() {
    let slow = Fake {
        chat_delay: Duration::from_millis(1500),
        ..Fake::default()
    };
    let (first, second) = (slow.clone().serve(), slow.serve());
    let rig = two("brain-both-slow", &first.url, &second.url);
    rig.set(json!({ "timeoutMs": 600 })).unwrap();

    for _ in 0..4 {
        assert_eq!(decision(&rig.ask("hi")).fallback, "timeout");
    }

    assert_eq!((asked(&first, CHAT), asked(&second, CHAT)), (4, 0));
}

#[test]
fn nfr_sec_01_an_imported_connection_confirmed_here_is_picked_by_itself() {
    let server = Fake::default().serve();
    let rig = Rig::bare("brain-confirmed");
    rig.connect(&format!("{}/v1", server.url), "on_device", "lmstudio");
    rig.set(json!({ "timeoutMs": 5000 })).unwrap();
    {
        let store = rig.store.lock().unwrap();
        store
            .save_setting("connections.imported", &json!([ID, OTHER]))
            .unwrap();
        store.confirm_connection(ID, "ready").unwrap();
        let noted = store.setting("connections.imported").unwrap();
        assert_eq!(noted, Some(json!([OTHER])));
    }

    assert_eq!(rig.ask("hi").state, State::Ran);
}

#[test]
fn con_02_a_model_is_said_to_run_here_only_after_the_check_passed() {
    let is_hung = Arc::new(AtomicBool::new(true));
    let server = hanging("GET /api/tags ", is_hung.clone());
    let rig = Rig::new("brain-unproven", &server.url);
    let is_on_device = |timeout_ms: u64| {
        rig.set(json!({ "timeoutMs": timeout_ms })).unwrap();
        let turn_id = decision(&rig.ask("hi")).turn_id.clone();
        let stored = view(&rig.store, &turn_id).unwrap().unwrap();
        assert_eq!(stored.model.as_deref(), Some(MODEL));
        stored.is_on_device
    };

    let unproven = is_on_device(200);
    is_hung.store(false, Ordering::SeqCst);

    assert_eq!((unproven, is_on_device(5000)), (false, true));
}

#[test]
fn fr_brain_07_tc_brain_029_a_second_press_as_the_first_ends_does_not_ask_again() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-second", &server.url);
    let turn = rig.turn("hi");

    let second = std::thread::scope(|scope| {
        // Holds the second press at `begin` until the first one has stored its decision.
        let gate = rig.brain.stops.lock().unwrap();
        let second = scope.spawn(|| rig.run_turn(&turn, false).0);
        std::thread::sleep(Duration::from_millis(300));
        let first = Brain::default();
        let first = run(&rig.store, &rig.secrets, &first, &turn, false);
        tauri::async_runtime::block_on(first).unwrap();
        drop(gate);
        second.join().unwrap()
    });

    assert_eq!((second.state, asked(&server, CHAT)), (State::Ran, 1));
}

#[test]
fn fr_brain_07_tc_brain_029_two_presses_at_once_ask_once() {
    let server = Fake {
        chat_delay: Duration::from_millis(300),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("brain-two", &server.url);
    let turn = rig.turn("hi");

    let mut states = std::thread::scope(|scope| {
        let presses = [(); 2].map(|_| scope.spawn(|| rig.run_turn(&turn, false).0.state));
        presses.map(|press| press.join().unwrap())
    });
    states.sort_by_key(|state| *state == State::Ran);

    assert_eq!(
        (states, asked(&server, CHAT)),
        ([State::Off, State::Ran], 1)
    );
}

#[test]
fn fr_brain_07_every_way_out_leaves_the_turn_free() {
    let server = endpoint(GOOD);
    let rig = Rig::new("brain-free", &server.url);
    let run_it = |turn: &str, is_direct| {
        let run = run(&rig.store, &rig.secrets, &rig.brain, turn, is_direct);
        tauri::async_runtime::block_on(run).is_ok()
    };
    let (direct, asked_twice, off) = (rig.turn("a"), rig.turn("b"), rig.turn("c"));

    let mut is_ok = vec![run_it("no such turn", false), run_it(&direct, true)];
    is_ok.extend([run_it(&asked_twice, false), run_it(&asked_twice, false)]);
    rig.set(json!({ "enabled": false })).unwrap();
    is_ok.push(run_it(&off, false));

    assert_eq!(is_ok, [false, true, true, true, true]);
    assert!(rig.brain.stops.lock().unwrap().running.is_empty());
}

#[test]
fn fr_exec_16_a_question_stopped_before_it_left_is_not_said_to_be_sent() {
    let server = Fake::ollama().serve();
    let rig = Rig::bare("brain-unsent");
    rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
    rig.set(json!({ "timeoutMs": 5000 })).unwrap();
    // Now the check is remembered, so nothing before the question notices the stop.
    rig.ask("hi");
    let turn = rig.turn("hi");

    rig.brain.cancel(&turn);
    let outcome = rig.run_turn(&turn, false).0;

    assert_eq!(rig.reason(&turn).as_deref(), Some("cancelled"));
    assert_eq!(decision(&outcome).prompt_versions["intent"], Value::Null);
    assert_eq!((rig.brain_usage().len(), asked(&server, CHAT)), (1, 1));
}

#[test]
fn nfr_sec_01_a_file_cannot_take_over_a_choice_whose_connection_was_removed() {
    for (at, mode) in [ImportMode::Merge, ImportMode::Replace]
        .into_iter()
        .enumerate()
    {
        let (mine, theirs) = (Fake::default().serve(), Fake::default().serve());
        let from = Rig::new(&format!("brain-file-from{at}"), &theirs.url);
        let file = from._dir.0.join("all.jsonl");
        from.store.lock().unwrap().export_archive(&file).unwrap();
        let mut rig = Rig::new(&format!("brain-file-into{at}"), &mine.url);
        {
            let store = rig.store.lock().unwrap();
            store.delete_connection(ID).unwrap();
            let brought = store.archive_connections(&file).unwrap();
            store.import_archive(&file, mode, &brought).unwrap();
            assert!(store.connection(ID).unwrap().is_some());
        }
        let chat = rig.store.lock().unwrap().new_conversation("t").unwrap();
        rig.conversation = chat;

        let outcome = rig.ask("ความลับ");

        assert_eq!(
            rig.reason(&decision(&outcome).turn_id).as_deref(),
            Some("no_connection")
        );
        assert!(theirs.requests().is_empty());
    }
}

#[test]
fn con_02_a_runtime_whose_list_fails_gets_no_text_and_no_remembered_yes() {
    let is_failing = Arc::new(AtomicBool::new(true));
    let failing = is_failing.clone();
    let server = Server::route(move |request, stream| {
        let fake = Fake::default();
        let is_list = request.starts_with("GET /api/tags ");
        let (status, body) = match is_list && failing.load(Ordering::SeqCst) {
            true => ("500 Internal Server Error", String::new()),
            false => fake.reply(request),
        };
        answer(status, "", &body)(stream);
    });
    let rig = Rig::new("brain-list500", &server.url);

    let refused = [(); 2].map(|_| {
        let outcome = rig.ask("ความลับ");
        let reason = rig.reason(&decision(&outcome).turn_id).unwrap();
        (reason, outcome.is_notice_due)
    });
    let sent = asked(&server, "POST ");
    is_failing.store(false, Ordering::SeqCst);

    // An outage like any other: said once (FR-BRAIN-09).
    let told_once = [true, false].map(|is_told| ("http_status".to_string(), is_told));
    assert_eq!((refused, sent), (told_once, 0));
    assert_eq!(rig.ask("hi").state, State::Ran);
}

/// A keychain that is there and will not give a key.
struct Locked;

impl crate::keychain::SecretStore for Locked {
    fn set(&self, _: &str, _: &str) -> std::result::Result<(), crate::keychain::KeychainError> {
        Ok(())
    }
    fn get(
        &self,
        _: &str,
    ) -> std::result::Result<Option<crate::keychain::Secret>, crate::keychain::KeychainError> {
        Err(crate::keychain::KeychainError::Unavailable)
    }
    fn delete(&self, _: &str) -> std::result::Result<(), crate::keychain::KeychainError> {
        Ok(())
    }
}

#[test]
fn fr_brain_09_an_unreadable_key_of_the_chosen_connection_is_told_once() {
    let server = Fake::default().serve();
    let rig = Rig::bare("brain-locked");
    rig.connect(&format!("{}/v1", server.url), "on_device", "openrouter");
    rig.set(json!({ "connectionId": ID, "model": MODEL }))
        .unwrap();
    let ask = |text: &str| {
        let turn = rig.turn(text);
        let run = run(&rig.store, &Locked, &rig.brain, &turn, false);
        tauri::async_runtime::block_on(run).unwrap().0
    };

    let told = [ask("one"), ask("two")].map(|o| (o.is_key_unreadable, o.is_notice_due));

    assert_eq!(told, [(true, true), (true, false)]);
    assert!(
        status(&rig.store, &Locked, &rig.brain)
            .unwrap()
            .is_key_unreadable
    );
    assert!(server.requests().is_empty());
}

#[test]
fn fr_brain_10_the_status_is_made_of_stored_decisions() {
    let server = Fake::default().serve();
    let rig = Rig::new("brain-status", &server.url);
    let empty = status(&rig.store, &rig.secrets, &rig.brain).unwrap();
    for text in ["one", "two"] {
        let turn = rig.turn(text);
        rig.run_turn(&turn, false);
        let store = rig.store.lock().unwrap();
        // The answer's own record, which the turn loop writes.
        store
            .add_usage(&NewUsage {
                kind: "chat".into(),
                conversation_id: Some(rig.conversation.clone()),
                turn_id: Some(turn),
                message_id: None,
                route_id: None,
                route_label: "r".into(),
                model_label: "m".into(),
                tokens_in: None,
                tokens_out: None,
                estimated: true,
                price_in_micros: None,
                price_out_micros: None,
                ttft_ms: None,
                total_ms: Some(999_999),
                status: "ok".into(),
                error_code: None,
            })
            .unwrap();
    }

    let made = status(&rig.store, &rig.secrets, &rig.brain).unwrap();

    assert_eq!((empty.sample_count, empty.p95_ms), (0, None));
    assert_eq!(made.sample_count, 2);
    assert!(made.p95_ms.unwrap() < 999_999);
    assert_eq!(made.last.unwrap().intent.as_deref(), Some("code_edit"));
}

#[test]
fn fr_brain_11_tc_brain_014_only_models_of_this_machine_are_listed_and_cloud_ones_marked() {
    let server = Fake {
        models: vec![MODEL, "gpt-oss:120b-cloud"],
        ..Fake::ollama()
    }
    .serve();
    let rig = Rig::new("brain-models", &server.url);
    rig.add(
        OTHER,
        "far",
        "https://api.openai.com/v1",
        "direct",
        "openai",
    );
    let listed = |connection_id: &str, model: &str| ListedModel {
        connection_id: connection_id.into(),
        model: model.into(),
    };
    let asked = vec![
        listed(ID, MODEL),
        listed(ID, "gpt-oss:120b-cloud"),
        listed(OTHER, "gpt-5"),
    ];

    let found = rig.local_models(asked);

    let found: Vec<_> = found.iter().map(|m| (m.model.as_str(), m.place)).collect();
    assert_eq!(
        found,
        [
            (MODEL, Place::Here),
            ("gpt-oss:120b-cloud", Place::Elsewhere)
        ]
    );
}

#[test]
fn fr_brain_11_15d_the_runtime_says_which_listed_models_are_local() {
    let server = Fake {
        models: vec!["alias", "other"],
        tags: Some(json!({ "remote_host": "https://ollama.com:443" })),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("brain-models-remote", &server.url);
    let listed = ["alias", "other", "not-in-the-list"].map(|model| ListedModel {
        connection_id: ID.into(),
        model: model.into(),
    });

    let found = rig.local_models(listed.into());

    let places: Vec<_> = found.iter().map(|m| m.place).collect();
    let expected = vec![Place::Elsewhere, Place::Elsewhere, Place::Unknown];
    assert_eq!((places, server.requests().len()), (expected, 1));
}

#[test]
fn fr_brain_11_15d_78_a_hung_runtime_does_not_take_the_time_of_another() {
    let hung = Server::route(|_, _| std::thread::sleep(LIST_LIMIT + Duration::from_secs(1)));
    let good = Fake::ollama().serve();
    // They are asked in the order they were added, so the good one is asked between two that hang.
    let rig = Rig::bare("brain-models-hung");
    let others = [
        "0198a000-0000-7000-8000-0000000000a1",
        "0198a000-0000-7000-8000-0000000000a2",
    ];
    for (id, server) in [(others[0], &hung), (ID, &good), (others[1], &hung)] {
        rig.add(id, id, &format!("{}/v1", server.url), "on_device", "ollama");
    }
    let listed = [others[0], ID, others[1]].map(|id| ListedModel {
        connection_id: id.into(),
        model: MODEL.into(),
    });

    let found = rig.local_models(listed.into());

    let places: Vec<_> = found.iter().map(|m| m.place).collect();
    assert_eq!(places, [Place::Unknown, Place::Here, Place::Unknown]);
}

#[test]
fn con_02_15d_76_a_runtime_that_is_neither_ollama_nor_lm_studio_gets_no_text() {
    // As LiteLLM behind the LM Studio preset: an OpenAI list and nothing of its own.
    let server = Server::route(|asked, stream| match asked.starts_with("GET /v1/models ") {
        true => answer(
            "200 OK",
            "",
            &json!({ "data": [{ "id": MODEL }] }).to_string(),
        )(stream),
        false => answer("404 Not Found", "", "{}")(stream),
    });
    let rig = Rig::new("brain-litellm", &server.url);

    let outcome = rig.ask("hi");

    let reason = rig.reason(&decision(&outcome).turn_id);
    assert_eq!(reason.as_deref(), Some("not_local"));
    assert_eq!(asked(&server, "POST "), 0);
}

#[test]
fn fr_brain_11_15d_a_variant_of_a_model_that_lm_studio_lists_can_be_chosen() {
    let server = Fake {
        models: vec!["google/gemma-4-26b-a4b"],
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("brain-variant", &server.url);
    let choose = |model: &str| rig.choose(json!({ "connectionId": ID, "model": model }));

    assert!(choose("google/gemma-4-26b-a4b@q4_k_m").is_ok());
    assert!(choose("other@q4_k_m").is_err());
}

/// A decision and its usage record as `run` leaves them; one that was not sent has no record.
fn keep_decision(rig: &Rig, duration_ms: i64, reason: Option<&str>, is_sent: bool) {
    let made = BrainDecision {
        turn_id: rig.turn("q"),
        duration_ms,
        is_schema_valid: true,
        fallback: if reason.is_some() { "error" } else { "none" }.into(),
        reason: reason.map(String::from),
        prompt_versions_json: json!({ "intent": is_sent.then_some("v1") }).to_string(),
        ..BrainDecision::default()
    };
    let row = rig.store.lock().unwrap().connection(ID).unwrap().unwrap();
    let asked = Asked {
        pick: Some(Pick {
            row,
            model: MODEL.into(),
        }),
        is_sent,
        ..Asked::default()
    };
    let store = rig.store.lock().unwrap();
    let usage = usage_of(&rig.conversation, &asked, &made);
    store.save_brain_decision(&made, usage.as_ref()).unwrap();
}

#[test]
fn fr_brain_08_p95_is_the_nearest_rank_of_the_calls_that_reached_the_model() {
    let rig = Rig::new("brain-p95", CLOSED_PORT);
    // 10, 20 .. 200 ms, out of order; the 19th of them is 190.
    for step in 0..20 {
        keep_decision(&rig, (step * 7 % 20 + 1) * 10, None, true);
    }
    for (reason, is_sent) in [
        ("cancelled", true),
        ("unreachable", true),
        ("no_model", false),
    ] {
        keep_decision(&rig, 9_999, Some(reason), is_sent);
    }

    let made = status(&rig.store, &rig.secrets, &rig.brain).unwrap();

    assert_eq!((made.p95_ms, made.sample_count), (Some(190), 20));
    // The newest one is shown although it was never sent.
    assert_eq!(made.last.unwrap().reason.as_deref(), Some("no_model"));
}

#[test]
fn fr_brain_11_the_screen_is_told_which_connections_nobody_confirmed() {
    let rig = Rig::new("brain-unconfirmed", CLOSED_PORT);
    let shown = || {
        let config = command::config(&rig.store, None, settings(&rig.store).unwrap()).unwrap();
        serde_json::to_value(config).unwrap()["unconfirmedConnections"].clone()
    };
    let save = |ids: Value| {
        let store = rig.store.lock().unwrap();
        store.save_setting("connections.imported", &ids).unwrap();
    };

    save(json!([ID]));
    assert_eq!(shown(), json!([ID]));
    let confirmed = rig.store.lock().unwrap().confirm_connection(ID, "ready");

    assert!(confirmed.unwrap());
    assert_eq!(shown(), json!([]));
}

/// The real step against a real model (TC-NFR-046, TC-NFR-029), every tenth answer off the schema:
/// `LITE_CODE_OLLAMA_URL=http://localhost:11434 LITE_CODE_BRAIN_MODEL=ministral-3:3b \
///  cargo test tc_nfr_046 -- --ignored --nocapture`
#[test]
#[ignore = "needs a running Ollama"]
fn nfr_perf_06_tc_nfr_046_tc_nfr_029_a_hundred_long_messages_with_a_real_model() {
    let url = std::env::var("LITE_CODE_OLLAMA_URL").expect("set LITE_CODE_OLLAMA_URL");
    let model = std::env::var("LITE_CODE_BRAIN_MODEL").unwrap_or(MODEL.into());
    let stand_in = Fake {
        content: V1.into(),
        models: vec![model.clone().leak()],
        ..Fake::ollama()
    }
    .serve();
    let rig = Rig::bare("brain-live");
    let real = format!("{}/v1", url.trim_end_matches('/'));
    rig.connect(&real, "on_device", "ollama");
    rig.add(
        OTHER,
        "stand-in",
        &format!("{}/v1", stand_in.url),
        "on_device",
        "ollama",
    );
    let wait = Duration::from_millis(settings(&rig.store).unwrap().timeout_ms);
    let message: String = "ช่วยแก้บั๊กหน้าล็อกอินให้หน่อย "
        .chars()
        .cycle()
        .take(10_000)
        .collect();

    let steps: Vec<(Duration, String, i64)> = (0..100)
        .map(|at| {
            let id = if at % 10 == 9 { OTHER } else { ID };
            rig.set(json!({ "connectionId": id, "model": model }))
                .unwrap();
            // Every step is asked for, also where the app would stop waiting (D179).
            rig.brain.pace.lock().unwrap().start_fresh();
            let turn = rig.turn(&message);
            let started = Instant::now();
            let (outcome, hold) = rig.run_turn(&turn, false);
            let took = started.elapsed();
            // As the app does after the step: it also loads a model that was not in memory yet.
            if let Some(hold) = hold {
                tauri::async_runtime::block_on(hold.send(&rig.store, &rig.secrets, &rig.brain));
            }
            let made = decision(&outcome);
            let end = made.reason.clone().or(made.intent.clone());
            (took, end.unwrap(), made.duration_ms)
        })
        .collect();

    // The rest of a slow step is what follows its deadline: storing the decision.
    let mut slowest: Vec<_> = steps.iter().enumerate().collect();
    slowest.sort_by_key(|(_, (took, ..))| std::cmp::Reverse(*took));
    for (at, (took, end, asked_ms)) in &slowest[..5] {
        println!("step {at}: {took:?}, {asked_ms} ms before storing, {end}");
    }

    let mut times: Vec<Duration> = steps.iter().map(|(took, ..)| *took).collect();
    times.sort();
    let skipped = steps
        .iter()
        .filter(|(_, end, _)| !INTENTS.contains(&end.as_str()));
    println!(
        "{model}: median {:?}, p95 {:?}, longest {:?}, skipped {} of 100",
        times[49],
        times[94],
        times[99],
        skipped.count()
    );
    let mut ends = std::collections::BTreeMap::new();
    for (_, end, _) in &steps {
        *ends.entry(end.as_str()).or_insert(0) += 1;
    }
    println!("{ends:?}");
    assert!(times[94] <= wait);
    assert!(times[99] <= wait + Duration::from_millis(100));
    let marked = steps.iter().skip(9).step_by(10);
    assert_eq!(marked.filter(|(_, end, _)| end == "off_schema").count(), 10);
}

#[test]
fn fr_brain_14_a_question_of_a_trial_is_asked_beside_the_chats_also_while_mini_brain_is_off() {
    let server = endpoint(r#"{"intent":"question"}"#);
    let rig = Rig::new("trial", &server.url);
    rig.set(json!({ "enabled": false })).unwrap();
    let trials = trial::Trials::default();
    trials.start(&rig.store).unwrap();
    let question =
        serde_json::from_value(json!({ "memory": [], "before": [], "text": "What is 2 + 3?" }));

    let turn_id = trials.ask(&question.unwrap()).unwrap();
    let place = trials.of(&turn_id).unwrap();
    let asked = run(&place.store, &rig.secrets, &place.brain, &turn_id, false);
    let (outcome, _) = tauri::async_runtime::block_on(asked).unwrap();

    assert_eq!(outcome.state, State::Ran);
    assert!(rig.brain_usage().is_empty());
    assert_eq!(
        rig.store.lock().unwrap().brain_times(9).unwrap(),
        Vec::<i64>::new()
    );
    // A turn of a chat is never taken for one of the run, and the run is gone when it ends.
    assert!(trials.of(&rig.turn("hi")).is_none());
    trials.end();
    assert!(trials.of(&turn_id).is_none());
}

#[test]
fn fr_brain_14_a_run_that_cannot_begin_leaves_no_trial() {
    let rig = Rig::new("trial-begin", "http://127.0.0.1:9");
    let trials = trial::Trials::default();
    let run = NewEvalRun {
        suite: "neither".into(),
        dataset_version: "v".into(),
        case_count: 1,
        route_label: "r".into(),
        model_label: "m".into(),
    };
    let question = json!({ "memory": [], "before": [], "text": "hi" });

    assert!(crate::eval::begin(&run, &rig.store, &trials).is_err());

    let asked = trials.ask(&serde_json::from_value(question).unwrap());
    assert!(asked.is_err());
}
