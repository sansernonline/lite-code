use super::{answer, quick, request, target, until_closed, Server, OPEN};
use crate::providers::commands::{on_page_load, relay};
use crate::providers::{CallError, Providers};
use std::io::Write;
use std::sync::{Arc, Mutex};
use tauri::ipc::InvokeResponseBody;
use tauri::webview::PageLoadEvent;

/// The messages one call sends: JSON text as it is, bytes as `raw:...`.
fn messages(providers: &Providers, url: &str, sent: &Mutex<Vec<String>>) {
    let relayed = tauri::async_runtime::block_on(relay(
        providers,
        &request("1", "POST", "/x"),
        || Ok(target(url)),
        |message| {
            sent.lock().unwrap().push(match message {
                InvokeResponseBody::Json(text) => text,
                InvokeResponseBody::Raw(bytes) => {
                    format!("raw:{}", String::from_utf8_lossy(&bytes))
                }
            });
            Ok(())
        },
    ));
    assert_eq!(relayed, Ok(()));
}

// tauri-client.ts reads exactly these names.
#[test]
fn fr_conn_02_a_call_is_sent_as_status_chunk_and_end() {
    let server = Server::start(answer("200 OK", "", "hi"));
    let sent = Mutex::default();

    messages(&quick(|_| {}), &server.url, &sent);

    assert_eq!(
        *sent.lock().unwrap(),
        [
            r#"{"status":200,"type":"status"}"#,
            "raw:hi",
            r#"{"type":"end"}"#
        ]
    );
}

#[test]
fn fr_conn_02_a_failed_call_is_sent_as_an_error_event_with_its_kind() {
    let sent = Mutex::default();

    messages(&quick(|_| {}), "http://127.0.0.1:1/base", &sent);

    assert_eq!(
        *sent.lock().unwrap(),
        [r#"{"kind":"unreachable","type":"error"}"#]
    );
    for (kind, name) in [
        (CallError::Timeout, "timeout"),
        (CallError::Unreachable, "unreachable"),
        (CallError::Refused, "refused"),
        (CallError::Cancelled, "cancelled"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), name);
    }
}

#[test]
fn nfr_rel_06_a_page_reload_cancels_every_call() {
    let server = Server::start(|stream| {
        let _ = stream.write_all(OPEN);
        until_closed(stream);
    });
    let providers = Arc::new(quick(|_| {}));
    let sent = Arc::new(Mutex::new(Vec::new()));
    let running = {
        let (providers, sent, url) = (providers.clone(), sent.clone(), server.url.clone());
        std::thread::spawn(move || messages(&providers, &url, &sent))
    };
    super::wait_for(|| !sent.lock().unwrap().is_empty());

    on_page_load(&providers, PageLoadEvent::Finished);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!running.is_finished(), "a finished load is not a reload");
    on_page_load(&providers, PageLoadEvent::Started);

    running.join().unwrap();
    assert_eq!(
        sent.lock().unwrap().last().unwrap(),
        r#"{"kind":"cancelled","type":"error"}"#
    );
}
