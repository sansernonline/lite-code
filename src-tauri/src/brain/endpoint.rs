//! The only way Mini Brain reaches a model: a local connection, checked here at the moment of the
//! call, through the app's HTTP client (no redirect, no proxy, FR-BRAIN-01, CON-07).
use super::Reason;
use crate::keychain::{api_key_entry, SecretStore};
use crate::providers::{self, CallError, Fetch, FetchError, Listing, Target};
use crate::store::Store;
use serde_json::Value;
use std::sync::Mutex;

pub const MAX_ANSWER_BODY: usize = 64 * 1024;
/// How long a call may run, and what stops it.
pub type Call<'a> = Fetch<'a>;

impl From<FetchError> for Reason {
    fn from(error: FetchError) -> Self {
        match error {
            FetchError::TooLarge => Self::TooLarge,
            FetchError::Call(CallError::Cancelled) => Self::Cancelled,
            FetchError::Call(CallError::Timeout) => Self::Timeout,
            FetchError::Call(_) => Self::Unreachable,
        }
    }
}

pub fn local_target(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    connection_id: &str,
) -> Result<Target, Reason> {
    providers::local_target(store, secrets, connection_id).map_err(|_| Reason::NoConnection)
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

impl Fetch<'_> {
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

    /// Before any text goes to a model: the runtime says that it runs here.
    pub async fn served_here(
        &self,
        target: Target,
        model: &str,
        is_ollama: bool,
    ) -> Result<(), Reason> {
        let listing = self.listing(target, is_ollama).await?;
        match &listing {
            _ if listing.place_of(model).is_local() => Ok(()),
            Listing::Failed => Err(Reason::HttpStatus),
            _ => Err(Reason::NotLocal),
        }
    }
}
