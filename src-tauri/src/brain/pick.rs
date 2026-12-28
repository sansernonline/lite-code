//! Which connection and model Mini Brain uses, and that the model really runs here.
use super::endpoint::{local_target, Call};
use super::{locked, Brain, Reason, Settings, REMOTE_CHECK_FOR};
use crate::keychain::SecretStore;
use crate::providers::{is_local_model, is_on_this_machine, MAX_LIST_BODY};
use crate::store::{ConnectionRow, Store};
use serde_json::json;
use std::sync::Mutex;

/// The ids of Ministral 3 3B (FR-BRAIN-11): Ollama's library and LM Studio's catalogue name it so.
const DEFAULT_MODELS: [&str; 2] = ["ministral-3:3b", "mistralai/ministral-3-3b"];
const MAX_REMEMBERED: usize = 32;

pub struct Pick {
    pub row: ConnectionRow,
    pub model: String,
}

impl Pick {
    pub fn is_ollama(&self) -> bool {
        self.row.preset_id.as_deref() == Some("ollama")
    }
}

/// Where the choice stands; `Err` keeps the pick when there was one to refuse. A connection that
/// fails is passed over; one that takes the rest of the time goes behind the others next turn.
pub async fn pick(
    brain: &Brain,
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    config: &Settings,
    call: &Call<'_>,
) -> Result<Pick, (Reason, Option<Pick>)> {
    let remembered = locked(&brain.found).clone();
    let rows =
        candidates(brain, store, config, remembered.as_ref()).map_err(|reason| (reason, None))?;
    let mut ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
    let mut worst = (Reason::NoConnection, None);
    for (at, row) in rows.into_iter().enumerate() {
        let known = remembered.as_ref().filter(|(id, _)| *id == row.id);
        let known = config.model.as_ref().or(known.map(|(_, model)| model));
        let (reason, refused) = match try_one(brain, store, secrets, row, known, call).await {
            Ok(found) => {
                if config.model.is_none() {
                    *locked(&brain.found) = Some((found.row.id.clone(), found.model.clone()));
                }
                return Ok(found);
            }
            Err(failed) => failed,
        };
        // The remembered one is tried first, so a failure means it is no longer good.
        *locked(&brain.found) = None;
        if reason == Reason::Timeout {
            // First the untried, then this one, then those that had used up its time.
            ids[..=at].reverse();
            ids.rotate_left(at + 1);
            *locked(&brain.order) = ids;
            return Err((reason, refused));
        }
        if reason == Reason::Cancelled {
            return Err((reason, refused));
        }
        if worst.0 != Reason::NotLocal {
            worst = (reason, refused);
        }
    }
    Err(worst)
}

async fn try_one(
    brain: &Brain,
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    row: ConnectionRow,
    known: Option<&String>,
    call: &Call<'_>,
) -> Result<Pick, (Reason, Option<Pick>)> {
    let model = match known {
        Some(model) => model.clone(),
        None => listed(store, secrets, &row, call)
            .await
            .map_err(|reason| (reason, None))?,
    };
    let found = Pick { row, model };
    match check(brain, store, secrets, &found, call).await {
        Ok(()) => Ok(found),
        Err(reason) => Err((reason, Some(found))),
    }
}

/// The chosen connection, or every local one that was set up on this machine (security finding 68):
/// the one that worked last, then in the order the last timeout left.
fn candidates(
    brain: &Brain,
    store: &Mutex<Store>,
    config: &Settings,
    remembered: Option<&(String, String)>,
) -> Result<Vec<ConnectionRow>, Reason> {
    let (rows, imported) = {
        let store = locked(store);
        let rows = store.connections().map_err(|_| Reason::NoConnection)?;
        let imported = store.imported_connections();
        (rows, imported.map_err(|_| Reason::NoConnection)?)
    };
    let mut found: Vec<_> = rows
        .into_iter()
        .filter(is_on_this_machine)
        .filter(|row| match &config.connection_id {
            Some(chosen) => *chosen == row.id,
            None => !imported.contains(&row.id),
        })
        .collect();
    let order = locked(&brain.order);
    found.sort_by_key(|row| {
        let is_other = remembered.is_none_or(|(id, _)| *id != row.id);
        let place = order.iter().position(|id| *id == row.id);
        (is_other, place.unwrap_or(usize::MAX))
    });
    match found.is_empty() {
        true => Err(Reason::NoConnection),
        false => Ok(found),
    }
}

async fn listed(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    row: &ConnectionRow,
    call: &Call<'_>,
) -> Result<String, Reason> {
    let target = local_target(store, secrets, &row.id)?;
    let list = call.json(target, "/models", None, MAX_LIST_BODY).await?;
    let ids = list["data"].as_array().into_iter().flatten();
    let mut ids = ids.filter_map(|m| m["id"].as_str());
    ids.find(|id| DEFAULT_MODELS.contains(&id.to_ascii_lowercase().as_str()))
        .map(String::from)
        .ok_or(Reason::NoModel)
}

/// Before any text goes out. A yes is kept for a moment, so that the wait time is not spent on it.
async fn check(
    brain: &Brain,
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    found: &Pick,
    call: &Call<'_>,
) -> Result<(), Reason> {
    if !is_local_model(&found.model) {
        return Err(Reason::NotLocal);
    }
    let key = json!([found.row.id, found.row.base_url, found.model]).to_string();
    let is_fresh = locked(&brain.checked)
        .get(&key)
        .is_some_and(|at| at.elapsed() < REMOTE_CHECK_FOR);
    if is_fresh {
        return Ok(());
    }
    let target = local_target(store, secrets, &found.row.id)?;
    call.served_here(target, &found.model, found.is_ollama())
        .await?;
    let mut checked = locked(&brain.checked);
    if checked.len() >= MAX_REMEMBERED {
        checked.clear();
    }
    checked.insert(key, std::time::Instant::now());
    Ok(())
}

/// TC-BRAIN-034: whether the user may choose this model, asked of the runtime now.
pub async fn is_choosable(
    brain: &Brain,
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    connection_id: &str,
    model: &str,
    call: &Call<'_>,
) -> bool {
    let row = locked(store).connection(connection_id).ok().flatten();
    let Some(row) = row.filter(is_on_this_machine) else {
        return false;
    };
    let found = Pick {
        row,
        model: model.into(),
    };
    brain.forget();
    check(brain, store, secrets, &found, call).await.is_ok()
}
