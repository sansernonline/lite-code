use super::{CallError, Limits, Providers, Reply, Request, Target};
use crate::keychain::Secret;
use reqwest::header::{HeaderMap, HeaderValue};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod client;
mod commands;
mod live;
mod place;
mod record;

pub const KEY: &str = "test-key-0123456789";

/// A one-file HTTP server on 127.0.0.1: it keeps every request and lets the test write the answer.
pub struct Server {
    pub url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start(answer: impl Fn(&mut TcpStream) + Send + Sync + 'static) -> Self {
        Self::route(move |_, stream| answer(stream))
    }

    /// As `start`, for an answer that depends on what was asked.
    pub fn route(answer: impl Fn(&str, &mut TcpStream) + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (seen, answer) = (requests.clone(), Arc::new(answer));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let (seen, answer) = (seen.clone(), answer.clone());
                std::thread::spawn(move || {
                    let request = read_request(&mut stream);
                    seen.lock().unwrap().push(request.clone());
                    answer(&request, &mut stream);
                });
            }
        });
        Self { url, requests }
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn read_request(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    loop {
        let read = stream.read(&mut buf).unwrap_or(0);
        bytes.extend_from_slice(&buf[..read]);
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        let Some(head) = text.find("\r\n\r\n") else {
            if read == 0 {
                break;
            }
            continue;
        };
        let length = text
            .lines()
            .find_map(|l| l.strip_prefix("content-length:")?.trim().parse().ok())
            .unwrap_or(0);
        if read == 0 || bytes.len() >= head + 4 + length {
            break;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn answer(status: &str, extra: &str, body: &str) -> impl Fn(&mut TcpStream) + Send + Sync {
    let text = format!(
        "HTTP/1.1 {status}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    move |stream| {
        let _ = stream.write_all(text.as_bytes());
    }
}

/// Headers of a body that ends only when the connection does.
pub const OPEN: &[u8] = b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n";

/// Waits until the client hangs up.
pub fn until_closed(stream: &mut TcpStream) {
    while stream.read(&mut [0; 64]).is_ok_and(|n| n > 0) {}
}

pub fn target(base_url: &str) -> Target {
    let mut headers = HeaderMap::new();
    headers.insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {KEY}")).unwrap(),
    );
    Target {
        base_url: base_url.into(),
        is_on_device: false,
        headers,
        key: Some(Secret::new(KEY.into())),
    }
}

pub fn request(id: &str, method: &str, path: &str) -> Request {
    Request {
        request_id: id.into(),
        connection_id: "c".into(),
        path: path.into(),
        method: method.into(),
        headers: Default::default(),
        body: None,
    }
}

#[derive(Default, Clone)]
pub struct Seen {
    pub status: Arc<Mutex<Option<u16>>>,
    pub body: Arc<Mutex<Vec<u8>>>,
}

impl Seen {
    pub fn len(&self) -> usize {
        self.body.lock().unwrap().len()
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body.lock().unwrap()).into_owned()
    }

    fn keep(&self, reply: Reply) {
        match reply {
            Reply::Status(status) => *self.status.lock().unwrap() = Some(status),
            Reply::Chunk(bytes) => self.body.lock().unwrap().extend(bytes),
        }
    }
}

/// Runs one call, reading the body as fast as it comes.
pub fn call(
    providers: &Providers,
    request: Request,
    target: Target,
    seen: &Seen,
) -> Result<(), CallError> {
    let id = request.request_id.clone();
    tauri::async_runtime::block_on(providers.call(
        &request,
        || Ok(target),
        |reply| {
            if let Reply::Chunk(bytes) = &reply {
                providers.ack(&id, bytes.len());
            }
            seen.keep(reply);
            Ok(())
        },
    ))
}

pub fn quick(change: impl FnOnce(&mut Limits)) -> Providers {
    let mut limits = Limits {
        idle: Duration::from_secs(5),
        ..Limits::default()
    };
    change(&mut limits);
    Providers::new(limits)
}

pub fn wait_for(what: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !what() {
        assert!(started.elapsed() < Duration::from_secs(5), "never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}
