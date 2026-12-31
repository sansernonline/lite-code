//! Connection records (API-SPEC 4.2.5). An add is finished by `confirm_connection`, after the test
//! passed; a record that never got there is removed with its key at the next start.
use super::preset::{data_route_for, is_allowed_base_url, profile, unknown_destination, Scheme};
use super::{CallError, Target};
use crate::keychain::{api_key_entry, is_connection_id, secret_hint, Secret, SecretStore};
use crate::store::{ConnectionRow, ImportedConnection, PricedModel, Store, StoreError};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

const MAX_NAME_CHARS: usize = 100;
const MAX_PRESET_ID_CHARS: usize = 100;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewConnection {
    pub name: String,
    pub dialect: String,
    pub base_url: String,
    pub preset_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSummary {
    pub id: String,
    pub name: String,
    pub dialect: String,
    pub base_url: String,
    pub preset_id: Option<String>,
    pub data_route: String,
    pub status: String,
    pub has_secret: bool,
    pub secret_hint: Option<String>,
    /// Those the user set (FR-MDL-03).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub model_prices: Vec<PricedModel>,
}

pub(super) fn locked(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn code(error: StoreError) -> String {
    error.code().into()
}

/// `ask` gets a destination the user has to agree to; it may wait, and no lock is held meanwhile.
pub fn add_connection(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    new: NewConnection,
    ask: impl FnOnce(&str) -> bool,
) -> Result<String, String> {
    let name = new.name.trim();
    let base_url = new.base_url.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err("invalid_name".into());
    }
    let is_long_preset = new
        .preset_id
        .as_ref()
        .is_some_and(|id| id.len() > MAX_PRESET_ID_CHARS);
    if is_long_preset {
        return Err("invalid_dialect".into());
    }
    let preset = profile(&new.dialect, new.preset_id.as_deref()).ok_or("invalid_dialect")?;
    let data_route = data_route_for(base_url, &preset.default_data_route);
    if !is_allowed_base_url(base_url, &data_route) {
        return Err("invalid_base_url".into());
    }
    let same_name = || -> Result<Option<ConnectionRow>, String> {
        let rows = locked(store).connections().map_err(code)?;
        Ok(rows.into_iter().find(|row| row.name == name))
    };
    if same_name()?.is_some_and(|row| row.status_checked_at.is_some()) {
        return Err("duplicate_name".into());
    }
    if unknown_destination(base_url).is_some_and(|destination| !ask(&destination)) {
        return Err("refused_by_user".into());
    }
    // An add that never finished (page reload, crash) must not keep its name. Its key goes first.
    if let Some(stale) = same_name()?.filter(|row| row.status_checked_at.is_none()) {
        remove_connection(store, secrets, &stale.id)?;
    }
    if same_name()?.is_some() {
        return Err("duplicate_name".into());
    }
    let row = ConnectionRow {
        id: Uuid::now_v7().to_string(),
        name: name.into(),
        dialect: new.dialect,
        base_url: base_url.into(),
        preset_id: new.preset_id,
        data_route,
        status: "unreachable".into(),
        status_checked_at: None,
    };
    // The name is UNIQUE, so an add that slipped in since the check above is refused here.
    locked(store).insert_connection(&row).map_err(code)?;
    Ok(row.id)
}

/// A connection from a file is held to the rules of a new one: the same address check, the route
/// decided here, and the user's Yes for a destination nobody vouched for. The first No also refuses
/// the unknown destinations after it, so a file cannot bury the user in questions. A connection that
/// is already `here`, unchanged, was agreed to before.
pub fn vet_imported(
    found: Vec<ImportedConnection>,
    here: &[ConnectionRow],
    mut ask: impl FnMut(&str) -> bool,
) -> Result<Vec<ImportedConnection>, String> {
    let mut accepted = Vec::new();
    let mut has_refused = false;
    for mut connection in found {
        let row = &mut connection.row;
        let preset = profile(&row.dialect, row.preset_id.as_deref()).ok_or("invalid_archive")?;
        row.data_route = data_route_for(&row.base_url, &preset.default_data_route);
        let is_named = !row.name.trim().is_empty() && row.name.chars().count() <= MAX_NAME_CHARS;
        let is_valid = is_connection_id(&row.id)
            && is_named
            && is_allowed_base_url(&row.base_url, &row.data_route);
        if !is_valid {
            return Err("invalid_archive".into());
        }
        let is_known = here.iter().any(|h| is_same_connection(h, row));
        if let Some(destination) = unknown_destination(&row.base_url).filter(|_| !is_known) {
            has_refused = has_refused || !ask(&destination);
            if has_refused {
                continue;
            }
        }
        accepted.push(connection);
    }
    Ok(accepted)
}

/// An imported connection keeps its id only when that cannot put a stored key behind another
/// destination: the same connection is here, or nothing here has the id and no key is under it.
/// Otherwise it gets a new id, so no key has to be deleted before the import is committed.
pub fn renew_ids(
    connections: &mut [ImportedConnection],
    here: &[ConnectionRow],
    secrets: &dyn SecretStore,
) -> Result<(), String> {
    for ImportedConnection { row, .. } in connections {
        let is_safe = match here.iter().find(|h| h.id == row.id) {
            Some(local) => is_same_connection(local, row),
            None => secrets
                .get(&api_key_entry(&row.id))
                .map_err(|e| e.to_string())?
                .is_none(),
        };
        if !is_safe {
            row.id = Uuid::now_v7().to_string();
        }
    }
    Ok(())
}

/// A finished record that sends the same key to the same address. The path counts: one host can
/// serve several accounts.
fn is_same_connection(local: &ConnectionRow, other: &ConnectionRow) -> bool {
    let address = |row: &ConnectionRow| {
        let url = Url::parse(row.base_url.trim_end_matches('/'));
        url.map(String::from).ok()
    };
    local.status_checked_at.is_some()
        && local.id == other.id
        && local.dialect == other.dialect
        && local.preset_id == other.preset_id
        && address(local).is_some_and(|a| Some(a) == address(other))
}

/// Only a connection that passed its test is kept (API-SPEC 4.3.3).
pub fn confirm_connection(store: &Mutex<Store>, id: &str, status: &str) -> Result<(), String> {
    if !matches!(status, "ready" | "quota_low") {
        return Err("invalid_status".into());
    }
    let is_found = locked(store).confirm_connection(id, status).map_err(code)?;
    is_found.then_some(()).ok_or("unknown_connection".into())
}

/// The key goes first: a failure there keeps the record, so the next try still finds it.
pub fn remove_connection(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    id: &str,
) -> Result<(), String> {
    if !is_connection_id(id) {
        return Err("unknown_connection".into());
    }
    secrets
        .delete(&api_key_entry(id))
        .map_err(|e| e.to_string())?;
    locked(store).delete_connection(id).map_err(code)
}

pub fn list_connections(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
) -> Result<Vec<ConnectionSummary>, String> {
    let rows = locked(store).connections().map_err(code)?;
    rows.into_iter()
        .filter(|row| row.status_checked_at.is_some())
        .map(|row| {
            let key = secrets
                .get(&api_key_entry(&row.id))
                .map_err(|e| e.to_string())?;
            let model_prices = locked(store).model_prices(&row.id).map_err(code)?;
            Ok(ConnectionSummary {
                model_prices,
                has_secret: key.is_some(),
                secret_hint: key.map(|k| secret_hint(k.expose())),
                id: row.id,
                name: row.name,
                dialect: row.dialect,
                base_url: row.base_url,
                preset_id: row.preset_id,
                data_route: row.data_route,
                status: row.status,
            })
        })
        .collect()
}

/// One key that cannot be deleted does not keep the others.
pub fn remove_unfinished(store: &Mutex<Store>, secrets: &dyn SecretStore) -> Result<(), String> {
    let rows = locked(store).connections().map_err(code)?;
    let mut result = Ok(());
    for row in rows.iter().filter(|row| row.status_checked_at.is_none()) {
        result = result.and(remove_connection(store, secrets, &row.id));
    }
    result
}

pub fn target_for(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    id: &str,
) -> Result<Target, CallError> {
    let row = locked(store).connection(id).ok().flatten();
    let row = row.ok_or(CallError::Refused)?;
    let preset = profile(&row.dialect, row.preset_id.as_deref()).ok_or(CallError::Refused)?;
    // Checked on every call too: the record may be older than the rule.
    if !is_allowed_base_url(&row.base_url, &row.data_route) {
        return Err(CallError::Refused);
    }
    let mut headers = HeaderMap::new();
    for (name, value) in &preset.auth.headers {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| CallError::Refused)?;
        let value = HeaderValue::from_str(value).map_err(|_| CallError::Refused)?;
        headers.insert(name, value);
    }
    let key = match preset.auth.scheme {
        Scheme::None => None,
        _ => secrets
            .get(&api_key_entry(id))
            .map_err(|_| CallError::Refused)?,
    };
    if let Some(key) = &key {
        insert_key(&mut headers, preset.auth.scheme, key)?;
    }
    Ok(Target {
        base_url: row.base_url,
        is_on_device: row.data_route == "on_device",
        headers,
        key,
    })
}

// simple: the HTTP library keeps its own copy of the header, which is freed but not wiped.
fn insert_key(headers: &mut HeaderMap, scheme: Scheme, key: &Secret) -> Result<(), CallError> {
    let (name, prefix) = match scheme {
        Scheme::Bearer => ("authorization", "Bearer "),
        Scheme::XApiKey => ("x-api-key", ""),
        Scheme::XGoogApiKey => ("x-goog-api-key", ""),
        Scheme::None => return Ok(()),
    };
    let mut text = Zeroizing::new(String::with_capacity(prefix.len() + key.expose().len()));
    text.push_str(prefix);
    text.push_str(key.expose());
    let mut value = HeaderValue::from_str(&text).map_err(|_| CallError::Refused)?;
    value.set_sensitive(true);
    headers.insert(name, value);
    Ok(())
}
