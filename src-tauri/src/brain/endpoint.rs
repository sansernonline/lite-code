//! The only way Mini Brain reaches a model: a local connection, checked here at the moment of the
//! call, through the app's HTTP client (no redirect, no proxy, FR-BRAIN-01, CON-07).
use super::{Reason, MAX_MODEL_CHARS};
use crate::keychain::{api_key_entry, SecretStore};
use crate::policy::is_hidden_char;
use crate::providers::{is_local, target_for, CallError, Providers, Reply, Request, Target};
use crate::store::{ConnectionRow, Store};
use serde_json::Value;
use std::sync::Mutex;
use tokio::time::{timeout_at, Instant};
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

pub const MAX_ANSWER_BODY: usize = 64 * 1024;
/// A runtime with many models lists all of them.
pub const MAX_LIST_BODY: usize = 1024 * 1024;

/// A confirmed connection to this machine on the `on_device` route.
pub fn is_on_this_machine(row: &ConnectionRow) -> bool {
    row.status_checked_at.is_some()
        && row.data_route == "on_device"
        && row.dialect == "openai_compat"
        && Url::parse(&row.base_url).is_ok_and(|url| is_local(&url))
}

/// What a name alone can rule out. Ollama runs `…:cloud` and `…-cloud` models on its own servers;
/// under another name only the runtime can tell (`served_here`).
pub fn is_local_model(model: &str) -> bool {
    let name = model.to_ascii_lowercase();
    let is_odd = |c: char| c.is_whitespace() || c.is_control() || is_hidden_char(c) || c == '@';
    !name.is_empty()
        && name.chars().count() <= MAX_MODEL_CHARS
        && !name.contains(is_odd)
        && !name
            .split(':')
            .any(|part| part == "cloud" || part.ends_with("-cloud"))
}

pub fn local_target(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    connection_id: &str,
) -> Result<Target, Reason> {
    let target = target_for(store, secrets, connection_id).map_err(|_| Reason::NoConnection)?;
    let is_here = Url::parse(&target.base_url).is_ok_and(|url| is_local(&url));
    (target.is_on_device && is_here)
        .then_some(target)
        .ok_or(Reason::NoConnection)
}

/// A connection that cannot be used because the keychain does not give its key.
pub fn is_key_unreadable(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    connection_id: &str,
) -> bool {
    local_target(store, secrets, connection_id).is_err()
        && secrets.get(&api_key_entry(connection_id)).is_err()
}

/// A runtime's own API sits beside the OpenAI one, not under it.
pub fn at_origin(mut target: Target) -> Result<Target, Reason> {
    let url = Url::parse(&target.base_url).map_err(|_| Reason::NoConnection)?;
    target.base_url = url.origin().ascii_serialization();
    Ok(target)
}

/// How long a call may run, and what stops it.
pub struct Call<'a> {
    pub providers: &'a Providers,
    pub deadline: Instant,
    pub cancel: &'a CancellationToken,
}

impl Call<'_> {
    /// The status and the body of one request.
    pub async fn send(
        &self,
        target: Target,
        path: &str,
        body: Option<&Value>,
        max_bytes: usize,
    ) -> Result<(u16, Vec<u8>), Reason> {
        if self.cancel.is_cancelled() {
            return Err(Reason::Cancelled);
        }
        let request = Request {
            request_id: Uuid::now_v7().to_string(),
            connection_id: String::new(),
            path: path.into(),
            method: if body.is_some() { "POST" } else { "GET" }.into(),
            headers: [("content-type".to_string(), "application/json".to_string())].into(),
            body: body.map(Value::to_string),
        };
        // Status, body, and whether the body passed the cap.
        let received = Mutex::new((0, Vec::new(), false));
        let call = self.providers.call(
            &request,
            || Ok(target),
            |reply| {
                let mut received = received.lock().unwrap_or_else(|e| e.into_inner());
                match reply {
                    Reply::Status(status) => received.0 = status,
                    Reply::Chunk(bytes) if received.1.len() + bytes.len() <= max_bytes => {
                        received.1.extend(bytes)
                    }
                    Reply::Chunk(_) => {
                        received.2 = true;
                        return Err(CallError::Refused);
                    }
                }
                Ok(())
            },
        );
        tokio::pin!(call);
        let stopped = self
            .cancel
            .run_until_cancelled(timeout_at(self.deadline, &mut call))
            .await;
        let done = match stopped {
            Some(Ok(done)) => done,
            interrupted => {
                // Cancelled and then awaited, so the call leaves the registry.
                self.providers.cancel(&request.request_id);
                let _ = call.await;
                return Err(match interrupted {
                    Some(_) => Reason::Timeout,
                    None => Reason::Cancelled,
                });
            }
        };
        let mut received = received.lock().unwrap_or_else(|e| e.into_inner());
        if received.2 {
            return Err(Reason::TooLarge);
        }
        done.map_err(|error| match error {
            CallError::Cancelled => Reason::Cancelled,
            CallError::Timeout => Reason::Timeout,
            CallError::Unreachable | CallError::Refused => Reason::Unreachable,
        })?;
        Ok((received.0, std::mem::take(&mut received.1)))
    }

    /// The JSON of a successful answer.
    pub async fn json(
        &self,
        target: Target,
        path: &str,
        body: Option<&Value>,
        max_bytes: usize,
    ) -> Result<Value, Reason> {
        let (status, bytes) = self.send(target, path, body, max_bytes).await?;
        if !(200..300).contains(&status) {
            return Err(Reason::HttpStatus);
        }
        serde_json::from_slice(&bytes).map_err(|_| Reason::BadBody)
    }

    /// Security finding 66: an Ollama model that runs elsewhere carries `remote_model` or
    /// `remote_host` in the list of its API, whatever its name. An Ollama connection must answer and
    /// list the model; another runtime may say that it has no such list, and nothing else (74).
    pub async fn served_here(
        &self,
        target: Target,
        model: &str,
        is_ollama: bool,
    ) -> Result<(), Reason> {
        let (status, bytes) = match self
            .send(at_origin(target)?, "/api/tags", None, MAX_LIST_BODY)
            .await
        {
            Err(Reason::TooLarge) => return Err(Reason::NotLocal),
            other => other?,
        };
        if status >= 500 {
            return Err(Reason::HttpStatus);
        }
        let listed: Option<Value> = serde_json::from_slice(&bytes).ok();
        let models = listed.as_ref().and_then(|list| list["models"].as_array());
        let Some(models) = models.filter(|_| status == 200) else {
            let has_no_list = !is_ollama && matches!(status, 200 | 404);
            return has_no_list.then_some(()).ok_or(Reason::NotLocal);
        };
        let latest = format!("{model}:latest");
        let mut found = models.iter().filter(|entry| {
            ["name", "model"]
                .iter()
                .any(|key| entry[key] == model || entry[key] == latest.as_str())
        });
        let is_elsewhere = |entry: &Value| {
            ["remote_model", "remote_host"]
                .iter()
                .any(|key| !entry[key].is_null() && entry[key] != "")
        };
        match found.next() {
            Some(first) if !is_elsewhere(first) && !found.any(is_elsewhere) => Ok(()),
            _ => Err(Reason::NotLocal),
        }
    }
}
