//! What the Mini Brain page reads: what really happened, and which models may be chosen.
use super::endpoint::{is_key_unreadable, is_local_model, is_on_this_machine};
use super::{db_failed, locked, settings, DecisionView};
use crate::keychain::SecretStore;
use crate::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Mutex;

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
}

pub fn status(store: &Mutex<Store>, secrets: &dyn SecretStore) -> Result<Status, String> {
    let chosen = settings(store)?.connection_id;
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
    })
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub connection_id: String,
    pub model: String,
    #[serde(default)]
    pub is_local: bool,
}

/// Of the models the screen lists, those of a connection on this machine; `is_local` says which of
/// them their name does not rule out. Choosing one asks the runtime (`choose`).
pub fn local_models(store: &Mutex<Store>, models: Vec<Model>) -> Result<Vec<Model>, String> {
    let store = locked(store);
    let here: HashSet<String> = store
        .connections()
        .map_err(db_failed)?
        .into_iter()
        .filter(is_on_this_machine)
        .map(|row| row.id)
        .collect();
    let found = models
        .into_iter()
        .filter(|m| here.contains(&m.connection_id));
    Ok(found
        .map(|m| Model {
            is_local: is_local_model(&m.model),
            ..m
        })
        .collect())
}
