use super::{call, quick, request, Seen};
use crate::providers::{add_connection, target_for, NewConnection};
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::Store;
use std::sync::Mutex;

/// `LITE_CODE_OLLAMA_URL=http://localhost:11434 cargo test ollama -- --ignored --nocapture`
#[test]
#[ignore = "needs a running Ollama"]
fn fr_conn_02_chats_with_ollama_through_the_real_client() {
    let url = std::env::var("LITE_CODE_OLLAMA_URL").expect("set LITE_CODE_OLLAMA_URL");
    let model = std::env::var("LITE_CODE_OLLAMA_MODEL").unwrap_or("qwen2.5:0.5b".into());
    let (dir, secrets) = (TempDir::new("ollama"), MemoryStore::default());
    let store = Mutex::new(Store::open(&dir.db(), &secrets).unwrap());
    let new = NewConnection {
        name: "Ollama".into(),
        dialect: "openai_compat".into(),
        base_url: format!("{}/v1", url.trim_end_matches('/')),
        preset_id: Some("ollama".into()),
    };
    let id = add_connection(&store, &secrets, new, |_| true).unwrap();
    let mut chat = request("live", "POST", "/chat/completions");
    chat.headers
        .insert("content-type".into(), "application/json".into());
    let message = serde_json::json!({ "role": "user", "content": "Say hi" });
    chat.body = Some(
        serde_json::json!({ "model": model, "stream": true, "messages": [message] }).to_string(),
    );
    let seen = Seen::default();

    let target = target_for(&store, &secrets, &id).unwrap();
    call(&quick(|_| {}), chat, target, &seen).unwrap();

    println!("{}", seen.text());
    assert_eq!(*seen.status.lock().unwrap(), Some(200));
    assert!(seen.text().contains("data: [DONE]"));
}
