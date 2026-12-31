//! FR-CONN-07 on the core's side: from a local-only workspace nothing goes to a model that is not
//! confirmed to run on this machine. The chat is found by the running turn, so a mistake in the web
//! code is caught. A web view that was taken over is not: it could open a turn in another chat.
use super::fetch::Fetch;
use super::place::{Place, LIST_LIMIT};
use super::record::{code, locked};
use super::{CallError, Providers, Request};
use crate::keychain::SecretStore;
use crate::store::{Store, StoreError};
use serde::de::IgnoredAny;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// They carry no words of a chat. The paths of the presets, without a query.
const MODEL_LISTS: [&str; 3] = ["/models", "/v1/models", "/v1beta/models"];

/// Where each model of a local connection runs, in the order asked.
pub async fn model_places(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    providers: &Providers,
    connection_id: &str,
    models: &[String],
) -> Vec<Place> {
    let fetch = Fetch {
        providers,
        deadline: Instant::now() + LIST_LIMIT,
        cancel: &CancellationToken::new(),
    };
    let listing = fetch.listing_of(store, secrets, connection_id).await;
    models.iter().map(|m| listing.place_of(m)).collect()
}

/// A model as the web view names it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelRef {
    pub connection_id: String,
    pub model: String,
}

/// Every one is confirmed to run on this machine.
pub async fn run_here(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    providers: &Providers,
    models: &[ModelRef],
) -> bool {
    for ModelRef {
        connection_id,
        model,
    } in models
    {
        let names = std::slice::from_ref(model);
        let places = model_places(store, secrets, providers, connection_id, names).await;
        if !places[0].is_local() {
            return false;
        }
    }
    !models.is_empty()
}

/// `None` asks about a chat that is not created yet.
pub fn chat_is_local_only(
    store: &Mutex<Store>,
    conversation_id: Option<&str>,
) -> Result<bool, String> {
    let store = locked(store);
    match conversation_id {
        // An unknown chat is held to the stricter rule.
        Some(id) => Ok(store
            .conversation_local_only(id)
            .map_err(code)?
            .unwrap_or(true)),
        None => store.new_chat_local_only().map_err(code),
    }
}

/// What the web view says about a request.
#[derive(Default)]
pub struct Origin<'a> {
    /// The running turn whose words it carries.
    pub turn_id: Option<&'a str>,
    /// The chat whose words it carries when no turn runs, as for the user's own summary (FR-CTX-14).
    pub conversation_id: Option<&'a str>,
    /// Where the user was told that the model runs.
    pub place: Option<Place>,
    /// That chat holds a file of a local-only folder (FR-CTX-09). Found by core.
    pub has_local_only_file: bool,
}

/// Before each request, tool rounds included: the model still runs where the user was told (75), and in
/// a local-only chat that is on this machine.
pub async fn check(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    providers: &Providers,
    request: &Request,
    origin: &Origin<'_>,
) -> Result<(), CallError> {
    if request.method == "GET" && MODEL_LISTS.contains(&request.path.as_str()) {
        return Ok(());
    }
    let (is_local_only, is_on_device) =
        rules(store, origin, &request.connection_id).map_err(|_| CallError::Refused)?;
    if !is_on_device {
        return match is_local_only {
            true => Err(CallError::LocalOnly),
            false => Ok(()),
        };
    }
    let is_of_chat =
        origin.turn_id.is_some() || origin.conversation_id.is_some() || origin.place.is_some();
    if !is_local_only && !is_of_chat {
        return Ok(());
    }
    let place = match request.body.as_deref().and_then(model_of) {
        Some(model) => {
            model_places(store, secrets, providers, &request.connection_id, &[model]).await[0]
        }
        None => Place::Unknown,
    };
    match origin.place {
        Some(told) if told != place => Err(CallError::PlaceChanged),
        _ if is_local_only && !place.is_local() => Err(CallError::LocalOnly),
        None if is_of_chat => Err(CallError::PlaceChanged),
        _ => Ok(()),
    }
}

/// Whether the words must stay on this machine, and whether the connection says that it does.
fn rules(
    store: &Mutex<Store>,
    origin: &Origin<'_>,
    connection_id: &str,
) -> Result<(bool, bool), StoreError> {
    let store = locked(store);
    let is_local_only = match (origin.turn_id, origin.conversation_id) {
        // A turn that is not running, or an unknown chat, is held to the stricter rule.
        (Some(id), _) => store.running_turn_local_only(id)?.unwrap_or(true),
        (None, Some(id)) => store.conversation_local_only(id)?.unwrap_or(true),
        // A request of no turn could carry the words of any chat.
        (None, None) => store.has_local_only_workspace()?,
    };
    let row = store.connection(connection_id)?;
    Ok((
        is_local_only || origin.has_local_only_file,
        row.is_some_and(|row| row.data_route == "on_device"),
    ))
}

#[derive(Deserialize)]
struct Named {
    model: String,
}

/// `None` when the body names more than one: Go, which Ollama is written in, also reads `Model` as
/// `model`, and the last one wins.
fn model_of(body: &str) -> Option<String> {
    // Refuses a repeated `model`.
    let named: Named = serde_json::from_str(body).ok()?;
    let fields: HashMap<String, IgnoredAny> = serde_json::from_str(body).ok()?;
    let names = fields
        .keys()
        .filter(|key| key.eq_ignore_ascii_case("model"));
    (names.count() == 1).then_some(named.model)
}
