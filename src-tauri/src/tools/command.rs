//! The web view's side of the tools. `tool_call` carries what the model asked; `pending_decide`
//! and the settings commands carry the user's own clicks.
use super::engine::{Answer, ApprovalPolicy, Call, Host, Outcome, Scope};
use super::events;
use super::messages;
use super::state::{Pending, Toolbox};
use crate::dialog;
use crate::policy::command::PolicyState;
use crate::policy::ActorType;
use crate::policy::{tidy, CautionLevel, PolicyConfig, Rule};
use crate::proc::Runner;
use crate::store::{AuditEntry, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// On a worker: a command or a fetch may take minutes.
async fn work<T: Send + 'static>(
    app: AppHandle,
    job: impl FnOnce(&Toolbox, Host, &AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let done = tauri::async_runtime::spawn_blocking(move || {
        let (store, runner) = (app.state::<Mutex<Store>>(), app.state::<Runner>());
        let policy = app.state::<PolicyState>();
        let host = Host {
            store: &store,
            runner: &runner,
            policy: &policy.0,
        };
        job(&app.state::<Toolbox>(), host, &app)
    });
    done.await.map_err(|_| "tool_failed")?
}

#[tauri::command]
pub async fn tool_list(conversation_id: Option<String>, app: AppHandle) -> Result<Value, String> {
    work(app, move |tools, host, _| {
        tools.list_tools(host, conversation_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn tool_call(call: Call, app: AppHandle) -> Result<Outcome, String> {
    work(app, move |tools, host, app| {
        let outcome = tools.call(host, &call)?;
        if let Outcome::AwaitingApproval { pending_id } = &outcome {
            let open = tools.pending(Some(&call.conversation_id));
            if let Some(pending) = open.iter().find(|p| &p.pending_id == pending_id) {
                let _ = app.emit("pending:created", events::created(pending));
            }
        }
        Ok(outcome)
    })
    .await
}

#[tauri::command]
pub async fn tool_policy_set(
    tool_key: String,
    policy: ApprovalPolicy,
    conversation_id: Option<String>,
    run_id: Option<String>,
    app: AppHandle,
) -> Result<(), String> {
    work(app, move |tools, host, _| {
        let run = conversation_id.as_deref().zip(run_id.as_deref());
        tools.set_policy(host, &tool_key, policy, run)
    })
    .await
}

#[tauri::command]
pub async fn thread_tool_set(
    conversation_id: String,
    tool_key: String,
    enabled: bool,
    app: AppHandle,
) -> Result<Value, String> {
    work(app, move |tools, host, _| {
        let tokens = tools.set_thread_tool(host, &conversation_id, &tool_key, enabled)?;
        Ok(json!({ "toolSchemaTokens": tokens }))
    })
    .await
}

#[tauri::command]
pub fn pending_list(tools: tauri::State<'_, Toolbox>) -> Vec<Pending> {
    tools.pending(None)
}

#[tauri::command]
pub fn pending_get(
    pending_id: String,
    tools: tauri::State<'_, Toolbox>,
) -> Result<Pending, String> {
    tools.pending_one(&pending_id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub(super) count: usize,
    pub(super) oldest_waiting_since: Option<i64>,
    pub(super) first: Option<Pending>,
}

#[tauri::command]
pub fn pending_summary(
    conversation_id: Option<String>,
    tools: tauri::State<'_, Toolbox>,
) -> Summary {
    tools.summary(conversation_id.as_deref())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decided {
    pending_id: String,
    call_id: String,
    outcome: Outcome,
}

#[tauri::command]
pub async fn pending_decide(
    pending_id: String,
    decision: Answer,
    scope: Scope,
    app: AppHandle,
) -> Result<Decided, String> {
    work(app, move |tools, host, app| {
        let (pending, outcome) = tools.decide(host, &pending_id, decision, scope)?;
        let _ = app.emit("pending:resolved", events::resolved(&pending_id, decision));
        Ok(Decided {
            pending_id,
            call_id: pending.call_id,
            outcome,
        })
    })
    .await
}

#[tauri::command]
pub fn policy_rule_list(policy: tauri::State<'_, PolicyState>) -> Vec<Rule> {
    let config = policy.0.lock().unwrap_or_else(|e| e.into_inner());
    config.allow_rules().to_vec()
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TypedRule {
    Path(String),
    Command(String),
}

impl TypedRule {
    fn rule(self) -> Rule {
        match self {
            // The gate judges real paths, so the rule is kept as one when it exists.
            Self::Path(p) => Rule::Path(match super::input::real(&p) {
                Ok(real) => real.display().to_string(),
                Err(_) => p,
            }),
            Self::Command(c) => tidy(Rule::Command(c)),
        }
    }
}

/// TC-TOOL-010: the one way to switch a question off, for what the user typed, after a native
/// warning the web view cannot answer.
#[tauri::command]
pub async fn policy_rule_upsert(rule: TypedRule, app: AppHandle) -> Result<(), String> {
    work(app, move |_, host, _| {
        add_rule(host, rule.rule(), |text| dialog::ask_one(0, text))
    })
    .await
}

pub(super) fn add_rule(
    host: Host,
    rule: Rule,
    ask: impl FnOnce(&str) -> bool,
) -> Result<(), String> {
    // A newline is not a space: a hidden character still reaches the check below.
    let rule = tidy(rule);
    // Refused rules are recorded and never reach the question.
    let checked = PolicyConfig::default().add_allow(rule.clone());
    let shown = match &rule {
        Rule::Path(text) | Rule::Command(text) => text.clone(),
    };
    if checked.is_ok() && !ask(&messages::rule_warning(&shown)) {
        return Err(messages::RULE_NOT_CONFIRMED.into());
    }
    host.db()
        .append_audit(&AuditEntry::for_allow_rule(&rule, &checked))
        .map_err(|_| messages::STORE_FAILED)?;
    checked.map_err(|e| e.message)?;
    let mut config = host.policy.lock().unwrap_or_else(|e| e.into_inner());
    if config.caution == CautionLevel::Balanced {
        config.caution = CautionLevel::AllowListed;
    }
    config.add_allow(rule).map_err(|e| e.message)
}

#[tauri::command]
pub async fn policy_rule_delete(rule: TypedRule, app: AppHandle) -> Result<(), String> {
    work(app, move |_, host, _| delete_rule(host, rule.rule())).await
}

/// The rule goes first: a failed audit row must not leave a question switched off.
pub(super) fn delete_rule(host: Host, rule: Rule) -> Result<(), String> {
    let mut config = host.policy.lock().unwrap_or_else(|e| e.into_inner());
    config.remove_allow(&rule);
    drop(config);
    let (Rule::Path(text) | Rule::Command(text)) = rule;
    let entry = AuditEntry {
        category: "policy_change",
        actor_type: ActorType::User.as_str(),
        actor_ref: None,
        action: "allow_rule_remove".into(),
        target: Some(text),
        result: "ok",
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: Value::Null,
    };
    host.db()
        .append_audit(&entry)
        .map_err(|_| messages::STORE_FAILED)?;
    Ok(())
}
