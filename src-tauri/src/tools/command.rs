//! The web view's side of the tools. `tool_call` carries what the model asked; `pending_decide`
//! and the settings commands carry the user's own clicks.
use super::attachments::{Attached, Sent, Wanted};
use super::engine::{Answer, ApprovalPolicy, Call, Host, Outcome, Scope};
use super::events;
use super::grants::{CreateGrant, UpdateGrant};
use super::messages;
use super::state::{Pending, Toolbox};
use crate::fs::{Grant, GrantExpiry, GrantLevel, GrantView};
use crate::keychain::app_secret_store;
use crate::policy::command::PolicyState;
use crate::policy::ActorType;
use crate::policy::{tidy, CautionLevel, PolicyConfig, Rule, RuleError};
use crate::proc::Runner;
use crate::providers::{run_here, ModelRef, Providers};
use crate::store::{AuditEntry, Store};
use crate::{dialog, file_dialog};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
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
    work(app, move |tools, host, app| {
        let run = conversation_id.as_deref().zip(run_id.as_deref());
        tools.set_policy(host, &tool_key, policy, run)?;
        // Which policy was stored is read back there.
        judge_again(app.clone(), tool_key);
        Ok(())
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

/// Behind the command that set the policy, which does not wait: a released call may take minutes.
fn judge_again(app: AppHandle, tool_key: String) {
    let job = work(app, move |tools, host, app| {
        tools.judge_again(
            host,
            &tool_key,
            |pending| {
                let told = events::resolved(&pending.pending_id, Answer::Approve);
                let _ = app.emit("pending:resolved", told);
            },
            |pending, outcome| {
                let told = events::outcome(&pending.pending_id, &outcome);
                let _ = app.emit("pending:outcome", told);
            },
        );
        Ok(())
    });
    tauri::async_runtime::spawn(job);
}

#[tauri::command]
pub async fn pending_decide(
    pending_id: String,
    decision: Answer,
    scope: Scope,
    app: AppHandle,
) -> Result<Decided, String> {
    work(app, move |tools, host, app| {
        let taken = || {
            let _ = app.emit("pending:resolved", events::resolved(&pending_id, decision));
        };
        let (pending, outcome) = tools.decide_with(host, &pending_id, decision, scope, taken)?;
        if matches!((decision, scope), (Answer::Approve, Scope::AlwaysForTool)) {
            judge_again(app.clone(), pending.tool_key.into());
        }
        Ok(Decided {
            pending_id,
            call_id: pending.call_id,
            outcome,
        })
    })
    .await
}

#[tauri::command]
pub async fn grant_list(
    workspace_id: Option<String>,
    conversation_id: Option<String>,
    app: AppHandle,
) -> Result<Vec<GrantView>, String> {
    work(app, move |tools, host, _| {
        let chat = conversation_id.as_deref();
        tools.grant_list(host, workspace_id.as_deref(), chat)
    })
    .await
}

/// The file is chosen in a box core opens; there is no argument for a path. `None`: cancelled.
#[tauri::command]
pub async fn attachment_add(
    conversation_id: Option<String>,
    takes_images: bool,
    app: AppHandle,
) -> Result<Option<Attached>, String> {
    work(app, move |tools, host, app| {
        let Some(path) = file_dialog::pick_attachment(crate::data::window_of(app))? else {
            return Ok(None);
        };
        tools
            .attach(host, conversation_id.as_deref(), &path, takes_images)
            .map(Some)
    })
    .await
}

/// Only one that was not sent yet.
#[tauri::command]
pub async fn attachment_remove(attachment_id: String, app: AppHandle) -> Result<(), String> {
    work(app, move |_, host, _| {
        host.db()
            .remove_attachment(&attachment_id)
            .map_err(|e| e.to_string())
    })
    .await
}

/// The name of the file that keeps this chat, with the files waiting to go, away from one of `models`.
#[tauri::command]
pub async fn attachment_held_back(
    conversation_id: Option<String>,
    attachment_ids: Vec<String>,
    models: Vec<ModelRef>,
    app: AppHandle,
) -> Result<Option<String>, String> {
    work(app, move |tools, host, app| {
        let chat = conversation_id.as_deref();
        let found = tools.local_only_file(&host.db(), chat, &attachment_ids);
        let Some(name) = found.map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let (providers, secrets) = (app.state::<Providers>(), app_secret_store());
        let asked = run_here(host.store, &secrets, &providers, &models);
        Ok((!tauri::async_runtime::block_on(asked)).then_some(name))
    })
    .await
}

#[tauri::command]
pub async fn attachment_content(wanted: Wanted, app: AppHandle) -> Result<Sent, String> {
    work(app, move |tools, host, _| {
        tools.attachment_content(host, &wanted)
    })
    .await
}

/// The folder is chosen in a box core opens; there is no argument for a path.
#[tauri::command]
pub async fn grant_create(
    workspace_id: Option<String>,
    level: GrantLevel,
    expiry: GrantExpiry,
    conversation_id: Option<String>,
    local_only: Option<bool>,
    app: AppHandle,
) -> Result<Option<Grant>, String> {
    let wanted = CreateGrant {
        workspace_id,
        level,
        expiry,
        conversation_id,
        local_only: local_only.unwrap_or(false),
    };
    work(app, move |tools, host, app| {
        let owner = crate::data::window_of(app);
        dialog::with_question(owner, dialog::ALREADY_ASKING.into(), |ask| {
            tools.grant_create(host, wanted, || pick_one_folder(owner), |text| ask(text))
        })
    })
    .await
}

/// One folder box at a time.
fn pick_one_folder(owner: isize) -> Result<Option<PathBuf>, String> {
    static OPEN: Mutex<()> = Mutex::new(());
    let _only = OPEN.try_lock().map_err(|_| dialog::ALREADY_ASKING)?;
    Ok(file_dialog::pick_folder(owner)?)
}

#[tauri::command]
pub async fn grant_update(
    grant_id: String,
    level: Option<GrantLevel>,
    expiry: Option<GrantExpiry>,
    conversation_id: Option<String>,
    local_only: Option<bool>,
    app: AppHandle,
) -> Result<Grant, String> {
    let wanted = UpdateGrant {
        grant_id,
        level,
        expiry,
        conversation_id,
        local_only,
    };
    work(app, move |tools, host, app| {
        let owner = crate::data::window_of(app);
        dialog::with_question(owner, dialog::ALREADY_ASKING.into(), |ask| {
            tools.grant_update(host, wanted, |text| ask(text))
        })
    })
    .await
}

#[tauri::command]
pub async fn grant_revoke(grant_id: String, app: AppHandle) -> Result<bool, String> {
    work(app, move |tools, host, _| {
        tools.grant_revoke(host, &grant_id)
    })
    .await
}

/// A row of the list: the rule, and why it no longer lets anything through.
#[derive(Serialize)]
pub struct ListedRule {
    #[serde(flatten)]
    rule: Rule,
    pub(super) unusable: Option<String>,
}

/// `read` looks at the disk, so it gets a copy and the lock is free again.
pub(super) fn on_a_copy<T>(
    policy: &Mutex<PolicyConfig>,
    read: impl FnOnce(&PolicyConfig) -> T,
) -> T {
    let copy = policy.lock().unwrap_or_else(|e| e.into_inner()).clone();
    read(&copy)
}

pub(super) fn listed(rules: &PolicyConfig) -> Vec<ListedRule> {
    let rows = rules.allow_rules().iter();
    rows.map(|rule| ListedRule {
        rule: rule.clone(),
        unusable: match rule {
            Rule::Path(path) => rule_trouble(path).map(String::from),
            Rule::Command(_) => None,
        },
    })
    .collect()
}

#[tauri::command(async)]
pub fn policy_rule_list(policy: tauri::State<'_, PolicyState>) -> Vec<ListedRule> {
    on_a_copy(&policy.0, listed)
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
            Self::Path(p) => Rule::Path(p),
            Self::Command(c) => tidy(Rule::Command(c)),
        }
    }
}

/// The gate judges real paths, so a folder rule is kept as one: an 8.3 name or a link names its
/// target of today, not whatever it is pointed at later. For a folder gone since, its name is kept
/// under the nearest one still there. A network path stays as typed, and is never opened.
fn as_real(rule: Rule) -> Rule {
    let Rule::Path(text) = rule else {
        return rule;
    };
    let resolved = Path::new(&text).ancestors().find_map(|parent| {
        let real = super::input::real(parent.to_str()?).ok()?;
        let rest = Path::new(&text).strip_prefix(parent).ok()?;
        Some(match rest.as_os_str().is_empty() {
            true => real,
            false => real.join(rest),
        })
    });
    Rule::Path(match resolved {
        Some(path) => path.display().to_string(),
        None => text,
    })
}

/// Why no path rule may name a path.
pub(super) enum RuleRefusal {
    Protected,
    HoldsApp,
    Other(String),
}

/// FR-EXEC-17: the folder or file a path rule may open, judged as a folder grant is. A folder that
/// holds Lite Code is refused too, since a rule writes with no question.
pub(super) fn rule_folder(text: &str) -> Result<PathBuf, RuleRefusal> {
    let typed = super::input::real(text).map_err(RuleRefusal::Other)?;
    let judged = crate::fs::grantable(&typed);
    // The app's folder is known by its canonical name, which `typed` is not.
    let is_program =
        std::fs::canonicalize(&typed).is_ok_and(|real| crate::app_folder::overlaps(&real));
    if is_program {
        return Err(RuleRefusal::HoldsApp);
    }
    let real = judged.map_err(|refusal| match refusal.as_str() {
        crate::fs::messages::PROTECTED_GRANT => RuleRefusal::Protected,
        _ => RuleRefusal::Other(refusal),
    })?;
    // Asked again of what is returned: a link may have turned between the two looks.
    if crate::app_folder::overlaps(&real) {
        return Err(RuleRefusal::HoldsApp);
    }
    Ok(PathBuf::from(crate::fs::plain(&real)))
}

/// Why a stored path rule must not be used now; `None` when it may.
fn rule_trouble(text: &str) -> Option<&'static str> {
    let refusal = match rule_folder(text) {
        Ok(real) => return (real != Path::new(text)).then_some(messages::RULE_POINTS_ELSEWHERE),
        Err(refusal) => refusal,
    };
    // A network path is refused from its text, and is not looked for.
    if matches!(&refusal, RuleRefusal::Other(words) if words == messages::NOT_ABSOLUTE) {
        return Some(messages::RULE_NOT_LOCAL);
    }
    if std::fs::canonicalize(text).is_err() {
        return Some(messages::RULE_FOLDER_GONE);
    }
    Some(match refusal {
        RuleRefusal::HoldsApp => messages::RULE_HOLDS_APP,
        RuleRefusal::Protected => messages::RULE_PROTECTED,
        RuleRefusal::Other(_) => messages::RULE_UNOPENABLE,
    })
}

/// The user's rules as the engine and the preview may use them now.
pub(crate) fn usable_rules(rules: PolicyConfig) -> PolicyConfig {
    rules
        .keeping_paths(|path| rule_trouble(path).is_none())
        .resolving(super::input::landing)
}

/// TC-TOOL-010: the one way to switch a question off, for what the user typed, after a native
/// warning the web view cannot answer.
#[tauri::command]
pub async fn policy_rule_upsert(rule: TypedRule, app: AppHandle) -> Result<(), String> {
    work(app, move |_, host, app| {
        let owner = crate::data::window_of(app);
        dialog::with_question(owner, dialog::ALREADY_ASKING.into(), |ask| {
            add_rule(host, rule.rule(), |text| ask(text))
        })
    })
    .await
}

pub(super) fn add_rule(
    host: Host,
    rule: Rule,
    ask: impl FnOnce(&str) -> bool,
) -> Result<(), String> {
    // A newline is not a space: a hidden character still reaches the check below.
    let typed = tidy(rule);
    let rule = as_real(typed.clone());
    // Refused rules are recorded and never reach the question.
    let checked = PolicyConfig::default()
        .add_allow(rule.clone())
        .and_then(|()| match &typed {
            Rule::Path(text) => rule_folder(text).map(drop).map_err(|refusal| RuleError {
                code: "path_refused",
                message: match refusal {
                    RuleRefusal::Protected => messages::RULE_ADD_PROTECTED.into(),
                    RuleRefusal::HoldsApp => messages::RULE_ADD_HOLDS_APP.into(),
                    RuleRefusal::Other(words) => words,
                },
            }),
            Rule::Command(_) => Ok(()),
        });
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
    config.remove_allow(&as_real(rule.clone()));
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
