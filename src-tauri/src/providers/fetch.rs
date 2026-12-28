//! A whole answer of a runtime on this machine, for the core's own use.
use super::{CallError, Providers, Reply, Request, Target};
use serde_json::Value;
use std::sync::Mutex;
use tokio::time::{timeout_at, Instant};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// How long a call may run, and what stops it.
pub struct Fetch<'a> {
    pub providers: &'a Providers,
    pub deadline: Instant,
    pub cancel: &'a CancellationToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    TooLarge,
    Call(CallError),
}

impl From<CallError> for FetchError {
    fn from(error: CallError) -> Self {
        Self::Call(error)
    }
}

impl Fetch<'_> {
    /// The status and the body of one request.
    pub async fn send(
        &self,
        target: Target,
        path: &str,
        body: Option<&Value>,
        max_bytes: usize,
    ) -> Result<(u16, Vec<u8>), FetchError> {
        if self.cancel.is_cancelled() {
            return Err(CallError::Cancelled.into());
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
                    Some(_) => CallError::Timeout.into(),
                    None => CallError::Cancelled.into(),
                });
            }
        };
        let mut received = received.lock().unwrap_or_else(|e| e.into_inner());
        if received.2 {
            return Err(FetchError::TooLarge);
        }
        done?;
        Ok((received.0, std::mem::take(&mut received.1)))
    }
}
