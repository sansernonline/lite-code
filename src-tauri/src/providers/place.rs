//! Where a model of a local connection runs. Ollama can run one on its own servers while the
//! connection still points at this machine, so the runtime is asked (CON-02, security finding 66).
use super::fetch::{Fetch, FetchError};
use super::preset::is_local;
use super::{target_for, CallError, Target};
use crate::brain::MAX_MODEL_CHARS;
use crate::keychain::SecretStore;
use crate::policy::is_hidden_char;
use crate::store::{ConnectionRow, Store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;
use url::Url;

/// A runtime with many models lists all of them.
pub const MAX_LIST_BODY: usize = 1024 * 1024;
pub const LIST_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Here,
    /// Handed to LM Studio on this machine, which may pass it to another one of the user's (D173).
    Runtime,
    Elsewhere,
    /// Not confirmed, so it is never called local.
    Unknown,
}

impl Place {
    pub fn is_local(self) -> bool {
        matches!(self, Self::Here | Self::Runtime)
    }
}

/// What a runtime says of its models.
pub enum Listing {
    /// By name, whether the model runs elsewhere.
    Models(HashMap<String, bool>),
    /// The names in the list of a confirmed LM Studio (D178).
    Studio(HashSet<String>),
    /// A runtime other than Ollama without `/api/tags`.
    NotOffered,
    Unreadable,
    /// The runtime is in trouble.
    Failed,
}

impl Listing {
    /// Of `/api/tags`. An Ollama connection must answer and list the model; another runtime may say
    /// that it has no such list, and nothing else (74).
    fn read(status: u16, bytes: &[u8], is_ollama: bool) -> Self {
        if status >= 500 {
            return Self::Failed;
        }
        let listed: Option<Value> = serde_json::from_slice(bytes).ok();
        let models = listed.as_ref().and_then(|list| list["models"].as_array());
        let Some(models) = models.filter(|_| status == 200) else {
            let has_no_list = !is_ollama && matches!(status, 200 | 404);
            return match has_no_list {
                true => Self::NotOffered,
                false => Self::Unreadable,
            };
        };
        let mut is_elsewhere_by_name = HashMap::new();
        for entry in models {
            let is_elsewhere = ["remote_model", "remote_host"]
                .iter()
                .any(|key| !entry[key].is_null() && entry[key] != "");
            for name in ["name", "model"]
                .iter()
                .filter_map(|key| entry[key].as_str())
            {
                *is_elsewhere_by_name.entry(name.into()).or_default() |= is_elsewhere;
            }
        }
        Self::Models(is_elsewhere_by_name)
    }

    /// Of `/api/v1/models` (lmstudio.ai/docs/developer/rest/list): only a list in LM Studio's own form
    /// tells it from a gateway that may send the words on.
    fn read_studio(status: u16, bytes: &[u8]) -> Self {
        #[derive(Deserialize)]
        struct Instance {
            id: String,
        }
        #[derive(Deserialize)]
        struct Model {
            key: String,
            loaded_instances: Vec<Instance>,
        }
        #[derive(Deserialize)]
        struct List {
            models: Vec<Model>,
        }
        if status >= 500 {
            return Self::Failed;
        }
        let list = serde_json::from_slice::<List>(bytes).ok();
        let Some(list) = list.filter(|list| status == 200 && !list.models.is_empty()) else {
            return Self::Unreadable;
        };
        let names = list.models.into_iter().flat_map(|model| {
            let instances = model.loaded_instances.into_iter().map(|i| i.id);
            instances.chain([model.key])
        });
        Self::Studio(names.collect())
    }

    pub fn place_of(&self, model: &str) -> Place {
        if is_cloud_name(model) {
            return Place::Elsewhere;
        }
        if !is_local_model(model) {
            return Place::Unknown;
        }
        let models = match self {
            Self::Models(models) => models,
            Self::Studio(names) => {
                // `name@variant`: the list holds the name.
                let name = model.split('@').next().unwrap_or(model);
                let is_listed = names.contains(model) || names.contains(name);
                return if is_listed {
                    Place::Runtime
                } else {
                    Place::Unknown
                };
            }
            Self::NotOffered | Self::Unreadable | Self::Failed => return Place::Unknown,
        };
        let found = [models.get(model), models.get(&format!("{model}:latest"))];
        match found.iter().flatten().copied().max() {
            Some(true) => Place::Elsewhere,
            Some(false) => Place::Here,
            None => Place::Unknown,
        }
    }
}

/// Ollama runs `…:cloud` and `…-cloud` models on its own servers.
fn is_cloud_name(model: &str) -> bool {
    model
        .to_ascii_lowercase()
        .split([':', '@'])
        .any(|part| part == "cloud" || part.ends_with("-cloud"))
}

/// What a name alone can rule out; under another name only the runtime can tell (`Listing`).
pub fn is_local_model(model: &str) -> bool {
    let is_odd = |c: char| c.is_whitespace() || c.is_control() || is_hidden_char(c);
    !model.is_empty()
        && model.chars().count() <= MAX_MODEL_CHARS
        && !model.contains(is_odd)
        && !is_cloud_name(model)
}

/// A confirmed connection to this machine on the `on_device` route.
pub fn is_on_this_machine(row: &ConnectionRow) -> bool {
    row.status_checked_at.is_some()
        && row.data_route == "on_device"
        && row.dialect == "openai_compat"
        && Url::parse(&row.base_url).is_ok_and(|url| is_local(&url))
}

pub fn local_target(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    connection_id: &str,
) -> Result<Target, CallError> {
    let target = target_for(store, secrets, connection_id)?;
    let is_here = Url::parse(&target.base_url).is_ok_and(|url| is_local(&url));
    (target.is_on_device && is_here)
        .then_some(target)
        .ok_or(CallError::Refused)
}

impl Fetch<'_> {
    /// One request, and a second to a runtime without `/api/tags`, however many models are asked about.
    pub async fn listing(&self, target: Target, is_ollama: bool) -> Result<Listing, FetchError> {
        let read = |status, bytes: &[u8]| Listing::read(status, bytes, is_ollama);
        let listing = self.list_at(&target, "/api/tags", read).await?;
        if !matches!(listing, Listing::NotOffered) {
            return Ok(listing);
        }
        self.list_at(&target, "/api/v1/models", Listing::read_studio)
            .await
    }

    async fn list_at(
        &self,
        target: &Target,
        path: &str,
        read: impl Fn(u16, &[u8]) -> Listing,
    ) -> Result<Listing, FetchError> {
        let target = target.at_origin().ok_or(CallError::Refused)?;
        match self.send(target, path, None, MAX_LIST_BODY).await {
            Err(FetchError::TooLarge) => Ok(Listing::Unreadable),
            Err(error) => Err(error),
            Ok((status, bytes)) => Ok(read(status, &bytes)),
        }
    }

    /// `Unreadable` for a connection that is not confirmed to be on this machine.
    pub async fn listing_of(
        &self,
        store: &Mutex<Store>,
        secrets: &(dyn SecretStore + Sync),
        connection_id: &str,
    ) -> Listing {
        let row = super::record::locked(store).connection(connection_id);
        let Some(row) = row.ok().flatten().filter(is_on_this_machine) else {
            return Listing::Unreadable;
        };
        let Ok(target) = local_target(store, secrets, connection_id) else {
            return Listing::Unreadable;
        };
        let is_ollama = row.preset_id.as_deref() == Some("ollama");
        let listing = self.listing(target, is_ollama).await;
        listing.unwrap_or(Listing::Unreadable)
    }
}
