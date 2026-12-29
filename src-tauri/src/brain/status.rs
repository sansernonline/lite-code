//! What the Mini Brain page reads: what really happened, and which models may be chosen.
use super::endpoint::{is_key_unreadable, Call};
use super::pace::Paused;
use super::{db_failed, locked, settings, Brain, DecisionView};
use crate::keychain::SecretStore;
use crate::providers::{is_on_this_machine, Place, LIST_LIMIT};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

const RECENT_CALLS: u32 = 500;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub last: Option<DecisionView>,
    /// Of the calls that reached the model; `None` before the first.
    pub p95_ms: Option<i64>,
    pub sample_count: usize,
    /// The chosen connection has a key that the keychain cannot give.
    pub is_key_unreadable: bool,
    /// `None` while the send waits.
    pub paused: Option<Paused>,
}

pub fn status(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    brain: &Brain,
) -> Result<Status, String> {
    let config = settings(store)?;
    let paused = {
        let mut pace = locked(&brain.pace);
        pace.follow(&config);
        pace.paused()
    };
    let chosen = config.connection_id;
    let is_key_unreadable = chosen.is_some_and(|id| is_key_unreadable(store, secrets, &id));
    let (last, mut times) = {
        let store = locked(store);
        let last = store.newest_brain_decision().map_err(db_failed)?;
        (last, store.brain_times(RECENT_CALLS).map_err(db_failed)?)
    };
    times.sort_unstable();
    // The nearest rank.
    let p95_ms = times.get((times.len() * 95).div_ceil(100).saturating_sub(1));
    Ok(Status {
        last: last.map(DecisionView::from),
        p95_ms: p95_ms.copied(),
        sample_count: times.len(),
        is_key_unreadable,
        paused,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedModel {
    pub connection_id: String,
    pub model: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub connection_id: String,
    pub model: String,
    pub place: Place,
}

/// Of the models the screen lists, those of a connection on this machine, and where its
/// runtime says that each runs. Each runtime is asked once, one after the other, and again when one is chosen (`choose`).
pub async fn local_models(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    models: Vec<ListedModel>,
) -> Result<Vec<Model>, String> {
    let rows = locked(store).connections().map_err(db_failed)?;
    let here = rows
        .into_iter()
        .filter(is_on_this_machine)
        .map(|row| row.id)
        .filter(|id| models.iter().any(|m| m.connection_id == *id));
    let mut listings = HashMap::new();
    for id in here {
        // A runtime that hangs takes only its own time (78).
        let call = Call {
            providers: &brain.providers,
            deadline: Instant::now() + LIST_LIMIT,
            cancel: &CancellationToken::new(),
        };
        let listing = call.listing_of(store, secrets, &id).await;
        listings.insert(id, listing);
    }
    let known = models.into_iter().filter_map(|m| {
        let listing = listings.get(&m.connection_id)?;
        Some(Model {
            place: listing.place_of(&m.model),
            connection_id: m.connection_id,
            model: m.model,
        })
    });
    Ok(known.collect())
}
