use super::{answer, request, wait_for, Server};
use crate::providers::commands::relay_allowed;
use crate::providers::local_only::{chat_is_local_only, model_places, run_here, ModelRef, Origin};
use crate::providers::{Place, Providers, Request};
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::{ConnectionRow, Store};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::InvokeResponseBody;

const LOCAL: &str = "0198a000-0000-7000-8000-000000000001";
const CLOUD: &str = "0198a000-0000-7000-8000-000000000002";

struct Rig {
    store: Mutex<Store>,
    secrets: MemoryStore,
    providers: Providers,
    chat: String,
    /// Running, in `chat`.
    turn: String,
    _dir: TempDir,
}

fn connection(id: &str, url: &str, data_route: &str, preset: &str) -> ConnectionRow {
    ConnectionRow {
        id: id.into(),
        name: preset.into(),
        dialect: "openai_compat".into(),
        base_url: format!("{url}/v1"),
        preset_id: Some(preset.into()),
        data_route: data_route.into(),
        status: "unreachable".into(),
        status_checked_at: None,
    }
}

impl Rig {
    fn new(name: &str, url: &str, preset: &str) -> Self {
        let dir = TempDir::new(name);
        let secrets = MemoryStore::default();
        let store = Store::open(&dir.db(), &secrets).unwrap();
        for row in [
            connection(LOCAL, url, "on_device", preset),
            connection(CLOUD, "https://api.example.invalid", "direct", "openai"),
        ] {
            store.insert_connection(&row).unwrap();
            store.confirm_connection(&row.id, "ready").unwrap();
        }
        let chat = store.new_conversation("t").unwrap();
        let question = r#"[{"type":"text","text":"q"}]"#;
        let turn = store.start_turn(&chat, question).unwrap().turn_id;
        Self {
            store: Mutex::new(store),
            secrets,
            providers: Providers::default(),
            chat,
            turn,
            _dir: dir,
        }
    }

    /// As an imported `workspaces` row can hold it.
    fn keep_local(self) -> Self {
        let sql = "UPDATE workspaces SET local_only = 1";
        self.store.lock().unwrap().conn().execute(sql, []).unwrap();
        self
    }

    fn places(&self, id: &str, models: &[&str]) -> Vec<Place> {
        let models: Vec<String> = models.iter().map(|m| m.to_string()).collect();
        let asked = model_places(&self.store, &self.secrets, &self.providers, id, &models);
        tauri::async_runtime::block_on(asked)
    }

    /// The first message the web view gets for one chat request.
    fn send(&self, id: &str, body: &str, turn_id: Option<&str>, place: Option<Place>) -> String {
        let mut asked = request("1", "POST", "/chat/completions");
        asked.connection_id = id.into();
        asked.body = Some(body.into());
        let origin = Origin {
            turn_id,
            place,
            ..Origin::default()
        };
        self.relayed(&asked, &origin)
    }

    fn relayed(&self, asked: &Request, origin: &Origin) -> String {
        let sent = Mutex::new(Vec::new());
        let relayed = relay_allowed(
            &self.store,
            &self.secrets,
            &self.providers,
            asked,
            origin,
            |message| {
                if let InvokeResponseBody::Json(text) = message {
                    sent.lock().unwrap().push(text);
                }
                Ok(())
            },
        );
        tauri::async_runtime::block_on(relayed).unwrap();
        let first = sent.lock().unwrap()[0].clone();
        first
    }
}

/// An Ollama with a model of its own, one it runs on its servers and one behind another name.
fn ollama() -> Server {
    let tags = json!({ "models": [
        { "name": "llama3:latest", "model": "llama3:latest" },
        { "name": "gpt-oss:120b-cloud", "remote_host": "https://ollama.com:443" },
        { "name": "mine", "model": "mine", "remote_model": "gpt-oss:120b" },
    ]});
    runtime("200 OK", tags)
}

fn runtime(status: &'static str, tags: Value) -> Server {
    Server::route(move |asked, stream| {
        if asked.starts_with("GET /api/tags ") {
            answer(status, "", &tags.to_string())(stream);
        } else {
            answer("200 OK", "", "{}")(stream);
        }
    })
}

fn chats(server: &Server) -> usize {
    let requests = server.requests();
    requests.iter().filter(|r| r.starts_with("POST ")).count()
}

const LOCAL_ONLY: &str = r#"{"kind":"local_only","type":"error"}"#;
const PLACE_CHANGED: &str = r#"{"kind":"place_changed","type":"error"}"#;
const ANSWERED: &str = r#"{"status":200,"type":"status"}"#;

#[test]
fn fr_conn_06_15d_one_request_says_where_every_model_of_a_connection_runs() {
    let server = ollama();
    let rig = Rig::new("place-list", &server.url, "ollama");

    let places = rig.places(LOCAL, &["llama3", "gpt-oss:120b-cloud", "mine", "gone"]);

    assert_eq!(
        places,
        [
            Place::Here,
            Place::Elsewhere,
            Place::Elsewhere,
            Place::Unknown
        ]
    );
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn fr_conn_06_15d_no_model_is_called_local_when_the_runtime_does_not_say_so() {
    for (at, (status, tags)) in [
        ("500 Internal Server Error", json!({})),
        ("404 Not Found", json!({})),
        ("200 OK", json!([])),
    ]
    .into_iter()
    .enumerate()
    {
        let server = runtime(status, tags);
        let rig = Rig::new(&format!("place-unknown{at}"), &server.url, "ollama");

        let places = rig.places(LOCAL, &["llama3", "big:cloud"]);

        assert_eq!(places, [Place::Unknown, Place::Elsewhere], "{status}");
    }
}

/// A runtime without `/api/tags` that answers `GET /api/v1/models` with `status` and `list`.
fn studio(status: &'static str, list: Value) -> Server {
    Server::route(move |asked, stream| {
        if asked.starts_with("GET /api/v1/models ") {
            answer(status, "", &list.to_string())(stream);
        } else if asked.starts_with("GET ") {
            // LM Studio's answer to a path it does not know.
            answer(
                "200 OK",
                "",
                r#"{"error":"Unexpected endpoint or method."}"#,
            )(stream);
        } else {
            answer("200 OK", "", "{}")(stream);
        }
    })
}

/// developer docs of LM Studio, rest/list, read 2026-12-29.
fn studio_list() -> Value {
    json!({ "models": [
        { "key": "google/gemma-4-26b-a4b", "loaded_instances": [] },
        { "key": "qwen", "loaded_instances": [{ "id": "my-qwen" }] },
    ]})
}

#[test]
fn fr_conn_06_15d_76_a_model_of_a_confirmed_lm_studio_is_handed_to_the_runtime() {
    let server = studio("200 OK", studio_list());
    let rig = Rig::new("place-studio", &server.url, "lmstudio");
    let named = [
        "google/gemma-4-26b-a4b",
        "google/gemma-4-26b-a4b@q4_k_m",
        "my-qwen",
        "other",
        "other@q4_k_m",
        "qwen@x:cloud",
    ];

    let places = rig.places(LOCAL, &named);

    use Place::{Elsewhere, Runtime, Unknown};
    let expected = [Runtime, Runtime, Runtime, Unknown, Unknown, Elsewhere];
    assert_eq!(places, expected);
    assert_eq!(rig.places(CLOUD, &["qwen"]), [Unknown]);
}

#[test]
fn fr_conn_06_15d_76_a_runtime_that_is_not_confirmed_as_lm_studio_is_unknown() {
    let entry = json!({ "key": "qwen", "loaded_instances": [] });
    for (at, (status, list)) in [
        ("404 Not Found", studio_list()),
        ("200 OK", json!({ "data": [{ "id": "qwen" }] })),
        ("200 OK", json!({ "models": [] })),
        ("200 OK", json!({ "models": [{ "key": "qwen" }] })),
        ("200 OK", json!({ "models": [entry, { "id": "x" }] })),
    ]
    .into_iter()
    .enumerate()
    {
        let server = studio(status, list.clone());
        let rig = Rig::new(&format!("place-other{at}"), &server.url, "lmstudio");

        assert_eq!(rig.places(LOCAL, &["qwen"]), [Place::Unknown], "{list}");
    }
}

#[test]
fn fr_conn_07_15d_76_a_local_only_chat_reaches_a_confirmed_lm_studio() {
    let server = studio("200 OK", studio_list());
    let rig = Rig::new("place-studio-kept", &server.url, "lmstudio").keep_local();
    let body = r#"{"model":"qwen"}"#;

    let sent = rig.send(LOCAL, body, Some(&rig.turn), Some(Place::Runtime));

    assert_eq!((sent.as_str(), chats(&server)), (ANSWERED, 1));
}

#[test]
fn fr_conn_06_15d_75_nothing_goes_to_a_model_that_moved_since_the_user_was_told() {
    let server = ollama();
    let rig = Rig::new("place-moved", &server.url, "ollama");
    let send = |id, model: &str, place| {
        let body = json!({ "model": model }).to_string();
        rig.send(id, &body, Some(&rig.turn), place)
    };

    let refused = [
        send(LOCAL, "mine", Some(Place::Here)),
        send(LOCAL, "gone", Some(Place::Here)),
        send(LOCAL, "llama3", Some(Place::Elsewhere)),
        // A turn must say what the user was told.
        send(LOCAL, "llama3", None),
    ];

    assert_eq!(refused, [PLACE_CHANGED; 4]);
    assert_eq!(chats(&server), 0);
    assert_eq!(send(LOCAL, "mine", Some(Place::Elsewhere)), ANSWERED);
    assert_eq!(send(LOCAL, "llama3", Some(Place::Here)), ANSWERED);
}

#[test]
fn fr_exec_16_15e_a_stop_while_the_place_is_asked_sends_nothing() {
    let is_released = Arc::new(AtomicBool::new(false));
    let released = is_released.clone();
    let server = Server::route(move |asked, stream| {
        if asked.starts_with("GET /api/tags ") {
            wait_for(|| released.load(Ordering::SeqCst));
        }
        let tags = json!({ "models": [{ "name": "llama3", "model": "llama3" }] });
        answer("200 OK", "", &tags.to_string())(stream);
    });
    let rig = Rig::new("place-stopped", &server.url, "ollama");

    let sent = std::thread::scope(|scope| {
        let body = r#"{"model":"llama3"}"#;
        let sending = scope.spawn(|| rig.send(LOCAL, body, Some(&rig.turn), Some(Place::Here)));
        wait_for(|| !server.requests().is_empty());
        rig.providers.cancel("1");
        is_released.store(true, Ordering::SeqCst);
        sending.join().unwrap()
    });

    assert_eq!(sent, r#"{"kind":"cancelled","type":"error"}"#);
    assert_eq!(chats(&server), 0);
}

#[test]
fn fr_conn_07_15d_79_the_core_finds_the_chat_by_its_running_turn() {
    let server = ollama();
    let rig = Rig::new("place-turn", &server.url, "ollama");
    let sql = "INSERT INTO workspaces (id, name, local_only, created_at, updated_at) \
               VALUES ('0198a000-0000-7000-8000-0000000000ff', 'kept', 1, 0, 0)";
    let store = |sql: &str| rig.store.lock().unwrap().conn().execute(sql, []).unwrap();
    store(sql);
    let send = || {
        let place = Some(Place::Elsewhere);
        rig.send(LOCAL, r#"{"model":"mine"}"#, Some(&rig.turn), place)
    };

    let running = send();
    store("UPDATE turns SET status = 'done'");
    let ended = send();

    assert_eq!([running.as_str(), ended.as_str()], [ANSWERED, LOCAL_ONLY]);
}

#[test]
fn con_02_15d_80_only_a_plain_model_list_passes_without_a_check() {
    let server = ollama();
    let rig = Rig::new("place-get", &server.url, "ollama").keep_local();
    let get = |path: &str| {
        let mut asked = request("1", "GET", path);
        asked.connection_id = LOCAL.into();
        rig.relayed(&asked, &Origin::default())
    };

    for path in [
        "/models?q=secret",
        "/models/secret",
        "/files",
        "/v1/models?",
    ] {
        assert_eq!(get(path), LOCAL_ONLY, "{path}");
    }

    assert_eq!(server.requests().len(), 0);
    for path in ["/models", "/v1/models", "/v1beta/models"] {
        assert_eq!(get(path), ANSWERED, "{path}");
    }
}

#[test]
fn fr_conn_07_15d_a_local_only_chat_reaches_only_a_model_confirmed_here() {
    let server = ollama();
    let rig = Rig::new("place-guard", &server.url, "ollama").keep_local();
    let refused = [
        (LOCAL, r#"{"model":"gpt-oss:120b-cloud"}"#),
        (LOCAL, r#"{"model":"mine"}"#),
        (LOCAL, r#"{"model":"gone"}"#),
        // Two names, of which the runtime may take the other one.
        (LOCAL, r#"{"model":"llama3","Model":"mine"}"#),
        (LOCAL, r#"{"model":"llama3","model":"mine"}"#),
        (LOCAL, r#"{"messages":[]}"#),
        (LOCAL, "not json"),
        (CLOUD, r#"{"model":"llama3"}"#),
    ];

    for (id, body) in refused {
        assert_eq!(
            rig.send(id, body, Some(&rig.turn), None),
            LOCAL_ONLY,
            "{body}"
        );
    }

    assert_eq!(chats(&server), 0);
    let here = rig.send(
        LOCAL,
        r#"{"model":"llama3"}"#,
        Some(&rig.turn),
        Some(Place::Here),
    );
    assert_eq!((here.as_str(), chats(&server)), (ANSWERED, 1));
}

#[test]
fn fr_conn_07_15d_a_request_that_names_no_running_turn_is_held_to_the_rule() {
    let server = ollama();
    let rig = Rig::new("place-nameless", &server.url, "ollama").keep_local();

    let sent =
        [None, Some("no-such-turn")].map(|turn| rig.send(LOCAL, r#"{"model":"mine"}"#, turn, None));

    assert_eq!(sent, [LOCAL_ONLY, LOCAL_ONLY]);
    assert_eq!(chats(&server), 0);
}

#[test]
fn fr_conn_07_15d_without_the_rule_a_request_of_no_turn_goes_out_unasked() {
    let server = ollama();
    let rig = Rig::new("place-open", &server.url, "ollama");

    let sent = rig.send(LOCAL, r#"{"model":"mine"}"#, None, None);

    assert_eq!(sent, ANSWERED);
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn fr_conn_07_15d_the_screen_is_told_which_chats_are_local_only() {
    let open = Rig::new("place-told-open", "http://127.0.0.1:9", "ollama");
    let kept = Rig::new("place-told-kept", "http://127.0.0.1:9", "ollama").keep_local();
    let told = |rig: &Rig, chat: Option<&str>| chat_is_local_only(&rig.store, chat).unwrap();

    assert!(!told(&open, None) && !told(&open, Some(&open.chat)));
    assert!(told(&kept, None) && told(&kept, Some(&kept.chat)));
    assert!(told(&open, Some("no-such-chat")));
}

#[test]
fn fr_conn_07_fr_ctx_14_a_request_of_no_turn_is_held_to_the_rule_of_the_chat_it_names() {
    let server = ollama();
    let asked_by = |rig: &Rig, id: &str, chat: &str, model: &str, place| {
        let mut asked = request("1", "POST", "/chat/completions");
        asked.connection_id = id.into();
        asked.body = Some(format!(r#"{{"model":"{model}"}}"#));
        let origin = Origin {
            conversation_id: Some(chat),
            place,
            ..Origin::default()
        };
        rig.relayed(&asked, &origin)
    };
    let rig = Rig::new("place-of-chat", &server.url, "ollama").keep_local();
    let chat = rig.chat.clone();
    assert_eq!(asked_by(&rig, CLOUD, &chat, "gpt", None), LOCAL_ONLY);
    let away = Some(Place::Elsewhere);
    let cloud_model = "gpt-oss:120b-cloud";
    assert_eq!(asked_by(&rig, LOCAL, &chat, cloud_model, away), LOCAL_ONLY);
    assert_eq!(chats(&server), 0);
    asked_by(&rig, LOCAL, &chat, "llama3", Some(Place::Here));
    assert_eq!(chats(&server), 1);

    // Another workspace is local-only, this chat's is not: only this chat's counts.
    let open = Rig::new("place-of-open-chat", &server.url, "ollama");
    let sql = "INSERT INTO workspaces (id, name, local_only, created_at, updated_at) \
               VALUES ('other', 'other', 1, 0, 0)";
    open.store.lock().unwrap().conn().execute(sql, []).unwrap();
    let chat = open.chat.clone();
    assert_eq!(
        asked_by(&open, CLOUD, "no-such-chat", "gpt", None),
        LOCAL_ONLY
    );
    assert_ne!(asked_by(&open, CLOUD, &chat, "gpt", None), LOCAL_ONLY);
}

#[test]
fn fr_ctx_09_fr_fs_13_models_run_here_only_when_the_runtime_says_so_of_every_one() {
    let server = ollama();
    let rig = Rig::new("run-here", &server.url, "ollama");
    let run = |models: &[(&str, &str)]| {
        let models: Vec<ModelRef> = models
            .iter()
            .map(|(id, model)| ModelRef {
                connection_id: id.to_string(),
                model: model.to_string(),
            })
            .collect();
        let asked = run_here(&rig.store, &rig.secrets, &rig.providers, &models);
        tauri::async_runtime::block_on(asked)
    };

    assert!(run(&[(LOCAL, "llama3")]));
    assert!(!run(&[(LOCAL, "llama3"), (CLOUD, "llama3")]));
    assert!(!run(&[(LOCAL, "mine")]));
    assert!(!run(&[(LOCAL, "gpt-oss:120b-cloud")]));
    assert!(!run(&[("unknown", "llama3")]));
    assert!(!run(&[]));
}

#[test]
fn fr_ctx_09_fr_fs_13_a_chat_with_a_local_only_file_sends_nothing_to_a_model_elsewhere() {
    let server = ollama();
    let rig = Rig::new("place-of-file", &server.url, "ollama");
    let send = |id: &str, model: &str, place| {
        let mut asked = request("1", "POST", "/chat/completions");
        asked.connection_id = id.into();
        asked.body = Some(format!(r#"{{"model":"{model}"}}"#));
        let origin = Origin {
            turn_id: Some(&rig.turn),
            place,
            has_local_only_file: true,
            ..Origin::default()
        };
        rig.relayed(&asked, &origin)
    };

    assert_eq!(send(CLOUD, "gpt", None), LOCAL_ONLY);
    let away = Some(Place::Elsewhere);
    assert_eq!(send(LOCAL, "gpt-oss:120b-cloud", away), LOCAL_ONLY);
    assert_eq!(chats(&server), 0);
    send(LOCAL, "llama3", Some(Place::Here));
    assert_eq!(chats(&server), 1);
}
