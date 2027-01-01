//! API-SPEC 4.2.7 `emergency_stop` and the proposed `resume_all` (screens round 22). Both are
//! reachable from every screen through the header button and Ctrl + . (FR-EXEC-16), and both are
//! audited as the user's action (UC-EXEC-040 step 3, DATA-DICTIONARY `audit_category`).
use super::messages;
use super::runner::{Runner, StopReport};
use crate::brain::Brain;
use crate::policy::ActorType;
use crate::providers::Providers;
use crate::store::{AuditEntry, Store};
use crate::tools::{report_cancelled, Toolbox};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{Emitter, Manager};

#[derive(Debug, Serialize)]
pub struct ResumeReport {
    pub resumed: Vec<String>,
}

/// Ends provider calls too (NFR-REL-06). Async so the up-to-2-second wait never blocks the window. The audit log is looked up, not
/// required, so the stop itself never waits on it.
#[tauri::command(async)]
pub fn emergency_stop(
    app: tauri::AppHandle,
    runner: tauri::State<'_, Runner>,
    providers: tauri::State<'_, Providers>,
) -> Result<StopReport, String> {
    if let Some(brain) = app.try_state::<Brain>() {
        brain.cancel_all();
    }
    stop_everything(
        app.try_state::<Toolbox>().as_deref(),
        &runner,
        &providers,
        app.try_state::<Mutex<Store>>().as_deref(),
        |name, payload| _ = app.emit(name, payload),
    )
}

/// The tools first, so nothing new is asked or fetched while the commands end.
pub(crate) fn stop_everything(
    tools: Option<&Toolbox>,
    runner: &Runner,
    providers: &Providers,
    audit: Option<&Mutex<Store>>,
    emit: impl Fn(&str, Value),
) -> Result<StopReport, String> {
    let cancelled = tools.map(|t| t.on_emergency_stop(runner));
    let report = stop_all(runner, providers, audit);
    // After the stop, which never waits on the store.
    if let Some(store) = audit {
        let store = store.lock().unwrap_or_else(|e| e.into_inner());
        if store.queue_hold_all().is_err() {
            eprintln!("queues not held");
        }
    }
    report_cancelled(audit, &cancelled.unwrap_or_default(), emit);
    report
}

#[tauri::command(async)]
pub fn resume_all(
    app: tauri::AppHandle,
    runner: tauri::State<'_, Runner>,
) -> Result<ResumeReport, String> {
    resume(&runner, app.try_state::<Mutex<Store>>().as_deref())
}

/// Stops first, then writes the row: a missing audit log never keeps work running.
pub(crate) fn stop_all(
    runner: &Runner,
    providers: &Providers,
    audit: Option<&Mutex<Store>>,
) -> Result<StopReport, String> {
    providers.cancel_all();
    let report = runner.emergency_stop();
    let details = json!({
        "stoppedRuns": report.stopped_runs,
        "killedProcesses": report.killed_processes,
        "stillRunning": report.still_running,
    });
    record(audit, "emergency_stop", details)
        .map_err(|cause| messages::not_audited(messages::STOPPED_ALL_DONE, &cause))?;
    Ok(report)
}

pub(crate) fn resume(
    runner: &Runner,
    audit: Option<&Mutex<Store>>,
) -> Result<ResumeReport, String> {
    let resumed = runner.resume_all();
    record(audit, "resume_all", json!({ "resumed": resumed }))
        .map_err(|cause| messages::not_audited(messages::RESUMED_ALL, &cause))?;
    Ok(ResumeReport { resumed })
}

fn record(audit: Option<&Mutex<Store>>, action: &str, details: Value) -> Result<(), String> {
    let entry = AuditEntry {
        category: "emergency_stop",
        actor_type: ActorType::User.as_str(),
        actor_ref: None,
        action: action.into(),
        target: None,
        result: "ok",
        command_request_id: None,
        device_id: None,
        user_id: None,
        details,
    };
    let audit = audit.ok_or(messages::AUDIT_NOT_OPEN)?;
    let store = audit.lock().map_err(|e| e.to_string())?;
    store.append_audit(&entry).map_err(|e| e.to_string())?;
    Ok(())
}
