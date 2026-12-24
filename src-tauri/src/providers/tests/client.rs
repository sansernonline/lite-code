use super::*;
use crate::proc::{RateLimits, Runner};
use crate::providers::target::request_url;
use std::sync::mpsc;
use std::time::Instant;

#[test]
fn nfr_sec_01_a_call_streams_the_status_and_the_body_with_the_records_key() {
    let server = Server::start(answer("200 OK", "", "hello"));
    let seen = Seen::default();

    let done = call(
        &quick(|_| {}),
        request("1", "GET", "/models"),
        target(&format!("{}/v1", server.url)),
        &seen,
    );

    assert_eq!(done, Ok(()));
    assert_eq!(*seen.status.lock().unwrap(), Some(200));
    assert_eq!(seen.text(), "hello");
    let sent = server.requests()[0].to_lowercase();
    assert!(sent.starts_with("get /v1/models http/1.1"));
    assert!(sent.contains(&format!("authorization: bearer {KEY}")));
}

#[test]
fn nfr_sec_01_a_redirect_is_refused_and_the_key_never_delivered() {
    let elsewhere = Server::start(answer("200 OK", "", "stolen"));
    for status in ["302 Found", "307 Temporary Redirect"] {
        let location = format!("location: {}/x\r\n", elsewhere.url);
        let server = Server::start(answer(status, &location, ""));
        let mut post = request("1", "POST", "/chat");
        post.body = Some("{}".into());
        let seen = Seen::default();

        let done = call(&quick(|_| {}), post, target(&server.url), &seen);

        assert_eq!(done, Err(CallError::Refused), "{status}");
        assert_eq!(*seen.status.lock().unwrap(), None);
    }
    assert_eq!(elsewhere.requests(), Vec::<String>::new());
}

#[test]
fn nfr_sec_01_path_tricks_never_leave_the_base_path() {
    let base = "https://api.example.com/v1";
    for path in [
        "",
        "models",
        ".evil.example/x",
        "@evil.example/x",
        "//evil.example/x",
        "/\\evil.example/x",
        "/..",
        "/../admin",
        "/%2e%2e/admin",
        "/.%2E/admin",
        "/a/../../admin",
        "/..\\admin",
        "/x\\..\\..\\admin",
        "/.\t./admin",
        "/.\n./admin",
        "/..%2fadmin",
        "/x%5C..%5Cadmin",
        "/x#fragment",
    ] {
        assert_eq!(request_url(base, path), None, "{path:?}");
    }
    for (path, expected) in [
        (
            "/chat/completions",
            "https://api.example.com/v1/chat/completions",
        ),
        (
            "/models?after=a%2Fb",
            "https://api.example.com/v1/models?after=a%2Fb",
        ),
        (
            "/m/g:stream?alt=sse",
            "https://api.example.com/v1/m/g:stream?alt=sse",
        ),
    ] {
        assert_eq!(request_url(base, path).unwrap().as_str(), expected);
    }
    // A base without a path, and one stored with a trailing slash.
    assert!(request_url("http://localhost:1", "/v1/models").is_some());
    assert_eq!(
        request_url("https://a.example/v1/", "/x").unwrap().path(),
        "/v1/x"
    );
}

#[test]
fn nfr_sec_01_a_refused_path_sends_nothing() {
    let server = Server::start(answer("200 OK", "", ""));

    let done = call(
        &quick(|_| {}),
        request("1", "GET", "/%2e%2e/admin"),
        target(&format!("{}/v1", server.url)),
        &Seen::default(),
    );

    assert_eq!(done, Err(CallError::Refused));
    assert!(server.requests().is_empty());
}

#[test]
fn nfr_sec_01_only_listed_caller_headers_are_sent() {
    let server = Server::start(answer("200 OK", "", ""));
    let mut request = request("1", "GET", "/x");
    for name in [
        "Authorization",
        "X-Api-Key",
        "x-goog-api-key",
        "Host",
        "Cookie",
        "Proxy-Authorization",
        "X-Other",
    ] {
        request.headers.insert(name.into(), "mine".into());
    }
    request
        .headers
        .insert("Content-Type".into(), "application/json".into());

    call(
        &quick(|_| {}),
        request,
        target(&server.url),
        &Seen::default(),
    )
    .unwrap();

    let sent = server.requests()[0].to_lowercase();
    assert!(!sent.contains("mine"), "{sent}");
    assert!(sent.contains("content-type: application/json"));
    assert!(sent.contains(&format!("authorization: bearer {KEY}")));
}

#[test]
fn nfr_sec_02_an_error_body_that_echoes_the_key_is_masked() {
    let server = Server::start(answer("401 Unauthorized", "", &format!("bad key {KEY}!")));
    let seen = Seen::default();

    call(
        &quick(|_| {}),
        request("1", "GET", "/x"),
        target(&server.url),
        &seen,
    )
    .unwrap();

    assert_eq!(*seen.status.lock().unwrap(), Some(401));
    assert_eq!(seen.text(), "bad key [redacted]!");
}

#[test]
fn nfr_sec_02_no_part_of_a_key_cut_at_the_error_body_cap_gets_through() {
    const CAP: usize = 64 * 1024;
    for lead in ["", "echo test-key-0123456789 again "] {
        // Exactly the cap arrives, ending in the first half of the key; the rest never does.
        let body = format!("{lead}{}{}", "x".repeat(CAP - lead.len() - 10), &KEY[..10]);
        let server = Server::start(move |stream| {
            let _ = stream.write_all(b"HTTP/1.1 500 Error\r\nconnection: close\r\n\r\n");
            let _ = stream.write_all(body.as_bytes());
            until_closed(stream);
        });
        let seen = Seen::default();

        call(
            &quick(|_| {}),
            request("1", "GET", "/x"),
            target(&server.url),
            &seen,
        )
        .unwrap();

        assert!(!seen.text().contains("test-key"), "{lead:?}");
        assert!(seen.len() > CAP / 2);
    }
}

#[test]
fn nfr_sec_01_a_line_break_in_an_allowed_header_is_refused_before_sending() {
    let server = Server::start(answer("200 OK", "", ""));
    for value in ["a\r\nx-api-key: mine", "a\nb", "a\rb"] {
        let mut request = request("1", "GET", "/x");
        request.headers.insert("accept".into(), value.into());

        let done = call(
            &quick(|_| {}),
            request,
            target(&server.url),
            &Seen::default(),
        );

        assert_eq!(done, Err(CallError::Refused), "{value:?}");
    }
    assert!(server.requests().is_empty());
}

#[test]
fn nfr_sec_02_errors_are_fixed_kinds_without_url_key_or_provider_text() {
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();

    let done = call(
        &quick(|_| {}),
        request("1", "GET", "/x?token=abc"),
        target(&format!("http://{closed}")),
        &Seen::default(),
    );

    assert_eq!(done, Err(CallError::Unreachable));
    let shown = serde_json::to_string(&done.unwrap_err()).unwrap();
    assert_eq!(shown, "\"unreachable\"");
}

#[test]
fn nfr_sec_01_an_oversized_request_or_an_unknown_method_is_refused_before_sending() {
    let server = Server::start(answer("200 OK", "", ""));
    let providers = quick(|l| l.max_body = 4);
    let mut big = request("1", "POST", "/x");
    big.body = Some("12345".into());

    for request in [big, request("2", "DELETE", "/x")] {
        let done = call(&providers, request, target(&server.url), &Seen::default());
        assert_eq!(done, Err(CallError::Refused));
    }
    assert!(server.requests().is_empty());
}

#[test]
fn nfr_rel_06_cancel_ends_the_upstream_call_within_2_seconds() {
    for sends_headers in [false, true] {
        let (closed, was_closed) = mpsc::channel();
        let closed = Mutex::new(closed);
        let server = Server::start(move |stream| {
            if sends_headers {
                let _ = stream.write_all(OPEN);
                let _ = stream.write_all(b"data");
            }
            until_closed(stream);
            let _ = closed.lock().unwrap().send(Instant::now());
        });
        let providers = Arc::new(quick(|_| {}));
        let (seen, url) = (Seen::default(), server.url.clone());
        let running = {
            let (providers, seen) = (providers.clone(), seen.clone());
            std::thread::spawn(move || {
                call(&providers, request("1", "POST", "/x"), target(&url), &seen)
            })
        };
        wait_for(|| !server.requests().is_empty() && (!sends_headers || seen.len() > 0));

        let cancelled_at = Instant::now();
        providers.cancel("1");

        assert_eq!(running.join().unwrap(), Err(CallError::Cancelled));
        let closed_at = was_closed.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(closed_at - cancelled_at < Duration::from_secs(2));
    }
}

#[test]
fn nfr_rel_06_a_cancel_that_arrives_before_its_call_still_cancels_it() {
    let server = Server::start(answer("200 OK", "", ""));
    let providers = quick(|_| {});

    providers.cancel("early");
    let done = call(
        &providers,
        request("early", "GET", "/x"),
        target(&server.url),
        &Seen::default(),
    );

    assert_eq!(done, Err(CallError::Cancelled));
    assert!(server.requests().is_empty());
}

#[test]
fn nfr_rel_06_emergency_stop_cancels_every_call_within_2_seconds() {
    let server = Server::start(until_closed);
    let providers = Arc::new(quick(|_| {}));
    let running: Vec<_> = ["a", "b", "c"]
        .into_iter()
        .map(|id| {
            let (providers, url) = (providers.clone(), server.url.clone());
            std::thread::spawn(move || {
                call(
                    &providers,
                    request(id, "POST", "/x"),
                    target(&url),
                    &Seen::default(),
                )
            })
        })
        .collect();
    wait_for(|| server.requests().len() == 3);
    let runner = Runner::new(RateLimits::default());

    let stopped_at = Instant::now();
    // Without a store the stop still happens and only the audit row is reported missing.
    let _ = crate::proc::command::stop_all(&runner, &providers, None);

    for call in running {
        assert_eq!(call.join().unwrap(), Err(CallError::Cancelled));
    }
    assert!(stopped_at.elapsed() < Duration::from_secs(2));
}

#[test]
fn nfr_rel_06_a_silent_provider_hits_the_idle_timeout() {
    for sends_headers in [false, true] {
        let server = Server::start(move |stream| {
            if sends_headers {
                let _ = stream.write_all(OPEN);
            }
            until_closed(stream);
        });
        let providers = quick(|l| l.idle = Duration::from_millis(200));

        let done = call(
            &providers,
            request("1", "POST", "/x"),
            target(&server.url),
            &Seen::default(),
        );

        assert_eq!(done, Err(CallError::Timeout));
    }
}

#[test]
fn fr_conn_02_a_get_that_drips_forever_hits_the_total_limit() {
    let server = Server::start(|stream| {
        let _ = stream.write_all(OPEN);
        while stream.write_all(b".").is_ok() {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let providers = quick(|l| l.total_get = Duration::from_millis(300));

    let done = call(
        &providers,
        request("1", "GET", "/x"),
        target(&server.url),
        &Seen::default(),
    );

    assert_eq!(done, Err(CallError::Timeout));
}

fn endless(stream: &mut TcpStream) {
    let _ = stream.write_all(OPEN);
    while stream.write_all(&[b'x'; 8192]).is_ok() {}
}

#[test]
fn fr_conn_02_an_endless_body_is_cut_at_the_size_limit() {
    let server = Server::start(endless);
    let providers = quick(|l| l.max_response = 1024 * 1024);
    let seen = Seen::default();

    let done = call(
        &providers,
        request("1", "POST", "/x"),
        target(&server.url),
        &seen,
    );

    assert_eq!(done, Err(CallError::Refused));
    assert!(seen.len() <= 1024 * 1024);
}

#[test]
fn fr_conn_02_a_slow_reader_holds_the_body_back() {
    const WINDOW: usize = 128 * 1024;
    const TOTAL: usize = 2 * 1024 * 1024;
    let server = Server::start(answer("200 OK", "", &"x".repeat(TOTAL)));
    let providers = Arc::new(quick(|l| l.window = WINDOW));
    let seen = Seen::default();
    let running = {
        let (providers, seen, url) = (providers.clone(), seen.clone(), server.url.clone());
        std::thread::spawn(move || {
            let request = request("1", "POST", "/x");
            tauri::async_runtime::block_on(providers.call(
                &request,
                || Ok(target(&url)),
                |reply| {
                    seen.keep(reply);
                    Ok(())
                },
            ))
        })
    };

    std::thread::sleep(Duration::from_millis(500));
    let unread = seen.len();
    let mut read = 0;
    while !running.is_finished() {
        let waiting = seen.len() - read;
        providers.ack("1", waiting);
        read += waiting;
        std::thread::sleep(Duration::from_millis(1));
    }

    assert!(unread > 0 && unread <= WINDOW, "{unread}");
    assert_eq!(running.join().unwrap(), Ok(()));
    assert_eq!(seen.len(), TOTAL);
}

#[test]
fn fr_conn_02_a_reader_that_stops_reading_ends_the_call() {
    let server = Server::start(endless);
    let providers = quick(|l| {
        l.window = 64 * 1024;
        l.idle = Duration::from_millis(200);
    });

    let done = tauri::async_runtime::block_on(providers.call(
        &request("1", "POST", "/x"),
        || Ok(target(&server.url)),
        |_| Ok(()),
    ));

    assert_eq!(done, Err(CallError::Timeout));
}

#[test]
fn fr_brain_11_on_device_refuses_a_host_that_is_not_this_machine() {
    let mut far = target("http://192.0.2.1:9");
    far.is_on_device = true;
    let started = Instant::now();

    let done = call(
        &quick(|_| {}),
        request("1", "GET", "/x"),
        far,
        &Seen::default(),
    );

    assert_eq!(done, Err(CallError::Refused));
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn fr_brain_11_on_device_ignores_the_system_proxy() {
    let proxy = Server::start(answer("200 OK", "", "from the proxy"));
    let server = Server::start(answer("200 OK", "", "from this machine"));
    // Read once, when the client is built; every other test calls loopback, which never uses a proxy.
    // A NO_PROXY that already names localhost would hide a client that does use the proxy.
    let excluded = std::env::var_os("NO_PROXY");
    std::env::remove_var("NO_PROXY");
    std::env::set_var("HTTP_PROXY", &proxy.url);
    let providers = quick(|_| {});
    let mut local = target(&server.url.replace("127.0.0.1", "localhost"));
    local.is_on_device = true;
    let seen = Seen::default();

    let done = call(&providers, request("1", "GET", "/x"), local, &seen);
    std::env::remove_var("HTTP_PROXY");
    if let Some(excluded) = excluded {
        std::env::set_var("NO_PROXY", excluded);
    }

    assert_eq!(done, Ok(()));
    assert_eq!(seen.text(), "from this machine");
    assert!(proxy.requests().is_empty());
}

#[test]
fn nfr_perf_01_the_rust_path_adds_at_most_150_ms() {
    let server = Server::start(answer("200 OK", "", "data: x\n\n"));
    let providers = quick(|_| {});
    let timed = |id: &str| {
        let started = Instant::now();
        call(
            &providers,
            request(id, "POST", "/x"),
            target(&server.url),
            &Seen::default(),
        )
        .unwrap();
        started.elapsed()
    };
    // The first call builds the HTTP client; that is paid once per app start, not per message.
    timed("warm");

    let mut took: Vec<Duration> = (0..5).map(|run| timed(&run.to_string())).collect();
    took.sort();

    // The median: the suite runs in parallel, and one stalled run says nothing about the path.
    println!("NFR-PERF-01: whole calls to a local server, fastest to slowest: {took:?}");
    assert!(took[2] < Duration::from_millis(150));
}
