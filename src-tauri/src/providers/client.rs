use super::preset::is_local;
use super::target::{request_headers, request_url};
use super::{CallError, Target};
use reqwest::{redirect, Method, Response};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// One message to the web view.
const PIECE_BYTES: usize = 64 * 1024;
/// An error body is only read to classify the failure.
const MAX_ERROR_BYTES: usize = 64 * 1024;
const MAX_LIVE_CALLS: usize = 64;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub request_id: String,
    pub connection_id: String,
    pub path: String,
    pub method: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    pub body: Option<String>,
}

pub enum Reply {
    Status(u16),
    Chunk(Vec<u8>),
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub connect: Duration,
    /// Longest silence, from the provider or from the web view.
    pub idle: Duration,
    /// Whole GET call: connection tests and model lists (FR-CONN-02).
    pub total_get: Duration,
    /// Bytes sent to the web view and not yet read.
    pub window: usize,
    pub max_response: usize,
    pub max_body: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(10),
            idle: Duration::from_secs(120),
            total_get: Duration::from_secs(30),
            window: 1024 * 1024,
            max_response: 64 * 1024 * 1024,
            max_body: 32 * 1024 * 1024,
        }
    }
}

struct Call {
    cancel: CancellationToken,
    /// Bytes the web view can still take.
    window: Semaphore,
}

#[derive(Default)]
struct Registry {
    live: HashMap<String, Arc<Call>>,
    /// A cancel can overtake the call it names; the last few are remembered.
    early_cancels: VecDeque<String>,
}

/// Every provider call in flight.
#[derive(Default)]
pub struct Providers {
    limits: Limits,
    registry: Mutex<Registry>,
    local: OnceLock<reqwest::Client>,
    remote: OnceLock<reqwest::Client>,
}

impl Providers {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }

    /// `target` is looked up after the call is registered, so a cancel reaches it from the start.
    pub async fn call(
        &self,
        request: &Request,
        target: impl FnOnce() -> Result<Target, CallError>,
        reply: impl Fn(Reply) -> Result<(), CallError>,
    ) -> Result<(), CallError> {
        let call = self.register(&request.request_id)?;
        let run = async {
            let exchange = self.exchange(request, target()?, &call, &reply);
            if request.method != "GET" {
                return exchange.await;
            }
            timeout(self.limits.total_get, exchange)
                .await
                .map_err(|_| CallError::Timeout)?
        };
        // Dropping the future closes the upstream connection.
        let done = call.cancel.run_until_cancelled(run).await;
        self.registry().live.remove(&request.request_id);
        done.unwrap_or(Err(CallError::Cancelled))
    }

    pub fn cancel(&self, request_id: &str) {
        let mut registry = self.registry();
        if let Some(call) = registry.live.get(request_id) {
            return call.cancel.cancel();
        }
        registry.early_cancels.push_back(request_id.into());
        if registry.early_cancels.len() > MAX_LIVE_CALLS {
            registry.early_cancels.pop_front();
        }
    }

    pub fn cancel_all(&self) {
        for call in self.registry().live.values() {
            call.cancel.cancel();
        }
    }

    /// The web view has read `bytes` of this call's body.
    pub fn ack(&self, request_id: &str, bytes: usize) {
        if let Some(call) = self.registry().live.get(request_id) {
            let unread = self.limits.window - call.window.available_permits();
            call.window.add_permits(bytes.min(unread));
        }
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn register(&self, request_id: &str) -> Result<Arc<Call>, CallError> {
        let mut registry = self.registry();
        if registry.live.len() >= MAX_LIVE_CALLS || registry.live.contains_key(request_id) {
            return Err(CallError::Refused);
        }
        let call = Arc::new(Call {
            cancel: CancellationToken::new(),
            window: Semaphore::new(self.limits.window),
        });
        if let Some(at) = registry
            .early_cancels
            .iter()
            .position(|id| id == request_id)
        {
            registry.early_cancels.remove(at);
            call.cancel.cancel();
        }
        registry.live.insert(request_id.into(), call.clone());
        Ok(call)
    }

    async fn exchange(
        &self,
        request: &Request,
        target: Target,
        call: &Call,
        reply: &impl Fn(Reply) -> Result<(), CallError>,
    ) -> Result<(), CallError> {
        let response = self.send(request, &target).await?;
        let status = response.status();
        if status.is_redirection() {
            return Err(CallError::Refused);
        }
        reply(Reply::Status(status.as_u16()))?;
        if status.is_success() {
            return self.stream(response, call, reply).await;
        }
        reply(Reply::Chunk(self.error_body(response, &target).await))
    }

    async fn send(&self, request: &Request, target: &Target) -> Result<Response, CallError> {
        let body = request.body.as_ref();
        let method = match request.method.as_str() {
            "GET" if body.is_none() => Method::GET,
            "POST" => Method::POST,
            _ => return Err(CallError::Refused),
        };
        if body.is_some_and(|b| b.len() > self.limits.max_body) {
            return Err(CallError::Refused);
        }
        let url = request_url(&target.base_url, &request.path).ok_or(CallError::Refused)?;
        let headers =
            request_headers(&target.headers, request.headers.iter()).ok_or(CallError::Refused)?;
        let is_local = is_local(&url);
        if target.is_on_device && !is_local {
            return Err(CallError::Refused);
        }
        let mut outgoing = self.client(is_local)?.request(method, url).headers(headers);
        if let Some(body) = body {
            outgoing = outgoing.body(body.clone());
        }
        self.within_idle(outgoing.send()).await?.map_err(kind)
    }

    /// This machine never goes through a proxy, and `localhost` can only mean loopback. Other hosts
    /// follow the system proxy: it tunnels https, so it sees the host name and never the key.
    fn client(&self, is_local: bool) -> Result<&reqwest::Client, CallError> {
        let cell = if is_local { &self.local } else { &self.remote };
        if let Some(client) = cell.get() {
            return Ok(client);
        }
        let mut builder = reqwest::Client::builder()
            .redirect(redirect::Policy::none())
            .referer(false)
            .connect_timeout(self.limits.connect);
        if is_local {
            let loopback = [
                SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
                SocketAddr::from((Ipv6Addr::LOCALHOST, 0)),
            ];
            builder = builder.no_proxy().resolve_to_addrs("localhost", &loopback);
        }
        let client = builder.build().map_err(|_| CallError::Refused)?;
        Ok(cell.get_or_init(|| client))
    }

    async fn within_idle<T>(&self, step: impl Future<Output = T>) -> Result<T, CallError> {
        timeout(self.limits.idle, step)
            .await
            .map_err(|_| CallError::Timeout)
    }

    async fn stream(
        &self,
        mut response: Response,
        call: &Call,
        reply: &impl Fn(Reply) -> Result<(), CallError>,
    ) -> Result<(), CallError> {
        let mut received = 0;
        while let Some(chunk) = self.within_idle(response.chunk()).await?.map_err(kind)? {
            received += chunk.len();
            if received > self.limits.max_response {
                return Err(CallError::Refused);
            }
            for piece in chunk.chunks(PIECE_BYTES.min(self.limits.window)) {
                let room = call.window.acquire_many(piece.len() as u32);
                self.within_idle(room)
                    .await?
                    .map_err(|_| CallError::Cancelled)?
                    .forget();
                reply(Reply::Chunk(piece.to_vec()))?;
            }
        }
        Ok(())
    }

    /// Bounded, and with the key masked in case the endpoint echoes it back (NFR-SEC-02).
    async fn error_body(&self, mut response: Response, target: &Target) -> Vec<u8> {
        let mut body = Vec::new();
        let mut is_whole = false;
        while body.len() < MAX_ERROR_BYTES {
            match self.within_idle(response.chunk()).await {
                Ok(Ok(Some(chunk))) => body.extend_from_slice(&chunk),
                Ok(Ok(None)) => {
                    is_whole = true;
                    break;
                }
                _ => break,
            }
        }
        if let Some(key) = target.key.as_ref().map(|k| k.expose()) {
            body = String::from_utf8_lossy(&body)
                .replace(key, "[redacted]")
                .into_bytes();
            // A body cut short, at the cap or otherwise, may end in the first part of an echoed key.
            if !is_whole {
                body.truncate(body.len().saturating_sub(key.len()));
            }
        }
        body.truncate(MAX_ERROR_BYTES);
        body
    }
}

// The error's own text is dropped: it quotes the URL.
fn kind(error: reqwest::Error) -> CallError {
    if error.is_timeout() {
        CallError::Timeout
    } else {
        CallError::Unreachable
    }
}
