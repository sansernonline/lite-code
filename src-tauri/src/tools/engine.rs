//! One call from the model and one decision from the user (FR-TOOL-06, 07, 10, 11).
use super::exec::fs_message;
use super::input::Input;
use super::messages;
use super::spec::Func;
use super::state::{Pending, Toolbox, MAX_OPEN};
use crate::brain::risk::{Advice, Question};
use crate::fs::FsError;
use crate::policy::{
    evaluate_and_record, facts_of, is_hidden_char, Action, ActorType, Caller, CautionLevel,
    Decision, ExternalSource, FileOp, PolicyConfig, Request, RiskLevel, ShellKind, Tool, TurnTaint,
    Verdict,
};
use crate::proc::messages::STOPPED_REQUEST;
use crate::proc::Runner;
use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const MAX_ID_CHARS: usize = 200;
pub(super) const SHELL: ShellKind = if cfg!(windows) {
    ShellKind::Cmd
} else {
    ShellKind::Bash
};

/// The app's parts a call needs.
#[derive(Clone, Copy)]
pub struct Host<'a> {
    pub store: &'a Mutex<Store>,
    pub runner: &'a Runner,
    pub policy: &'a Mutex<PolicyConfig>,
}

impl Host<'_> {
    pub(super) fn db(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The user's rules as they may be used now.
    pub(super) fn rules(&self) -> PolicyConfig {
        // Checking looks at the disk: on a copy, with the lock free again.
        super::command::on_a_copy(self.policy, |rules| {
            super::command::usable_rules(rules.clone())
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    pub conversation_id: String,
    /// One run of the model loop; "allow for this run" ends with it.
    pub run_id: String,
    pub call_id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolResult {
    pub origin: &'static str,
    pub content: String,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    /// The call could not be done; the text says why.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_error: bool,
    /// The command ended without an exit code after it began: how much of it was done is not known.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unfinished: bool,
    /// The page a refusal of core's own sends the user to. Never read out of what a call said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<&'static str>,
}

/// API-SPEC `tool_call.state`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    tag = "state"
)]
pub enum Outcome {
    Done {
        result: ToolResult,
    },
    AwaitingApproval {
        pending_id: String,
    },
    Denied {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        page: Option<&'static str>,
    },
}

pub(super) fn denied(message: impl Into<String>) -> Outcome {
    let message = message.into();
    Outcome::Denied {
        page: messages::page_of(&message),
        message,
    }
}

/// An error the model reads and may correct (FR-AGT-05).
pub(super) fn failed(content: impl Into<String>) -> Outcome {
    Outcome::Done {
        result: ToolResult {
            origin: "tool_result",
            content: content.into(),
            truncated: false,
            exit_code: None,
            http_status: None,
            is_error: true,
            unfinished: false,
            page: None,
        },
    }
}

/// The file layer's own refusal, which the model reads as a failure.
pub(super) fn files_failed(error: FsError) -> Outcome {
    let mut outcome = failed(fs_message(error));
    if let Outcome::Done { result } = &mut outcome {
        result.page = messages::page_of(&result.content);
    }
    outcome
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Approve,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    ThisCall,
    ThisRun,
    AlwaysForTool,
    AlwaysForPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalPolicy {
    AskEvery,
    AllowThisRun,
    AllowAlways,
}

/// A call the gate and the policy let through, with the pending id its approval is bound to.
pub(super) struct Approved {
    pub pending_id: String,
    pub by_user: bool,
}

/// What the gate and the policy say about a call they do not refuse.
pub(super) enum Gate {
    Ask(Judged),
    Go(Approved),
}

/// What the card says about the level.
#[derive(Default)]
pub(super) struct Judged {
    pub risk: Option<u8>,
    pub advice: Option<Advised>,
}

/// What Mini Brain said of a command, and the level that makes with the parser's own.
#[derive(Debug, Clone, Serialize)]
pub(super) struct Advised {
    #[serde(flatten)]
    pub advice: Advice,
    #[serde(skip)]
    pub level: RiskLevel,
}

impl Toolbox {
    /// What a model asked for. It can never approve: the most it gets is a pending request.
    pub fn call(&self, host: Host, call: &Call) -> Result<Outcome, String> {
        if host.runner.is_halted() {
            return Ok(denied(STOPPED_REQUEST));
        }
        let ids = [&call.conversation_id, &call.run_id, &call.call_id];
        if ids.iter().any(|id| id.chars().count() > MAX_ID_CHARS) {
            return Ok(failed(messages::TOO_LARGE));
        }
        let Some(func) = Func::parse(&call.name) else {
            return Ok(failed(messages::UNKNOWN_TOOL));
        };
        if !self.has_chat(host, &call.conversation_id)? {
            return Ok(denied(messages::UNKNOWN_CHAT));
        }
        self.recall_history(host, &call.conversation_id);
        if let Some(refusal) = self.closed_to(host, call, func)? {
            return Ok(denied(refusal));
        }
        let mut input = match Input::parse(func, &call.args) {
            Ok(input) => input,
            Err(message) => return Ok(failed(message)),
        };
        self.settle(host, &call.conversation_id, &mut input);
        // Before the gate, since it can take seconds: what the user changed or stopped meanwhile counts.
        let advice = self.advice_on(host, call, func, &input);
        if advice.as_ref().is_some_and(|a| a.advice.is_stopped()) {
            return Ok(denied(STOPPED_REQUEST));
        }
        if let Some(refusal) = self.closed_to(host, call, func)? {
            return Ok(denied(refusal));
        }
        let gate = match self.gate(host, call, func, &input, advice)? {
            Ok(gate) => gate,
            Err(refusal) => return Ok(denied(refusal)),
        };
        if let Some(refused) = self.preflight(host, &call.conversation_id, &input)? {
            return Ok(refused);
        }
        match gate {
            Gate::Go(approved) => Ok(self.execute(host, call, &input, approved)),
            Gate::Ask(judged) => Ok(self.ask(host, call, func, input, judged)),
        }
    }

    /// Why this chat or turn has no such tool now.
    fn closed_to(
        &self,
        host: Host,
        call: &Call,
        func: Func,
    ) -> Result<Option<&'static str>, String> {
        if self.is_off(host, &call.conversation_id, func.group())? {
            return Ok(Some(messages::TOOL_OFF));
        }
        // The web view offers a planning turn no such tool; this holds when it is wrong.
        let is_planning = !func.only_reads() && self.is_planning(host, &call.run_id)?;
        Ok(is_planning.then_some(messages::PLANNING))
    }

    /// D151 after a restart: a chat whose stored history holds outside content has read it, as far
    /// as this run of the app can tell. Looked at before the chat's first call stores anything, and
    /// taken as read when it cannot be looked at.
    fn recall_history(&self, host: Host, conversation: &str) {
        if self.state().recalled.contains(conversation) {
            return;
        }
        let has_outside = host.db().has_outside_content(conversation).unwrap_or(true);
        let mut state = self.state();
        if state.recalled.insert(conversation.into()) && has_outside {
            state.taint(conversation, ExternalSource::ToolResult("history".into()));
        }
    }

    /// Fills in what the model left open, so the request names what will really happen.
    fn settle(&self, host: Host, conversation: &str, input: &mut Input) {
        if let Input::Shell { cwd, .. } | Input::Code { cwd, .. } = input {
            if cwd.is_none() {
                *cwd = self.default_folder(host, conversation);
            }
        }
    }

    /// The inner `Err` is a refusal no answer of the user can change.
    pub(super) fn gate(
        &self,
        host: Host,
        call: &Call,
        func: Func,
        input: &Input,
        advice: Option<Advised>,
    ) -> Result<Result<Gate, String>, String> {
        let (sources, is_allowed, asks_every_time) = {
            let mut state = self.state();
            let run = state.run(&call.conversation_id, &call.run_id, &self.checkpoints);
            let is_allowed = run.allowed.contains(&func);
            let asks_every_time = state.asks_every_time(&call.conversation_id);
            let sources = state.sources_of(&call.conversation_id);
            (sources, is_allowed, asks_every_time)
        };
        let outside: Vec<_> = sources.into_iter().filter(is_outside).collect();
        let is_outside = !outside.is_empty();
        let policy = self.policy_of(&host.db(), func);
        let pending_id = Uuid::now_v7().to_string();
        let go = |by_user| {
            Gate::Go(Approved {
                pending_id: pending_id.clone(),
                by_user,
            })
        };

        let Some(action) = self.action(input) else {
            // The web: no command and no file, but it sends an address out.
            let may = is_allowed || policy == ApprovalPolicy::AllowAlways;
            return Ok(Ok(if may && !is_outside && !asks_every_time {
                go(true)
            } else {
                Gate::Ask(Judged::default())
            }));
        };
        // Reading never asks because of what was read before it (BR-EXEC-090).
        let taint = if func.only_reads() { &[] } else { &outside[..] };
        let mut request = request(func, action, taint);
        if let Some(advised) = &advice {
            request = request
                .with_brain_risk(advised.level)
                .with_brain_reason(advised.advice.code());
        }
        let decision = self.evaluate(host, request, asks_every_time)?;
        let judged = Judged {
            risk: Some(decision.final_risk.as_db() as u8),
            advice,
        };
        Ok(Ok(match decision.verdict {
            Verdict::Deny => return Ok(Err(decision.message.unwrap_or_default())),
            _ if func.only_reads() => {
                let may = is_allowed || policy == ApprovalPolicy::AllowAlways;
                match decision.verdict == Verdict::Allow && may {
                    true => go(false),
                    false => Gate::Ask(judged),
                }
            }
            // Only a path or pattern the user typed allows a write or a command.
            Verdict::Allow if func != Func::Code => go(false),
            _ if is_allowed && !decision.must_ask && !is_outside => go(true),
            _ => Gate::Ask(judged),
        }))
    }

    /// FR-EXEC-05: what Mini Brain says of a command and the level that makes. `None` when it is off, or
    /// when the parser refuses the line or has it at the top level already, as it has every program.
    fn advice_on(&self, host: Host, call: &Call, func: Func, input: &Input) -> Option<Advised> {
        let advisor = self.advisor()?;
        let Input::Shell { command, .. } = input else {
            return None;
        };
        let sources = self.state().sources_of(&call.conversation_id);
        let line = self.action(input)?;
        let facts = facts_of(&request(func, line, &[]), &host.rules())?;
        let advice = advisor(&Question {
            stop_id: &format!("{}:{}", call.run_id, call.call_id),
            conversation_id: &call.conversation_id,
            command,
            facts: &facts,
            is_after_outside: sources.iter().any(is_outside),
        });
        self.state().count_advice(&call.conversation_id, &advice);
        let level = advice.level(facts.risk)?;
        Some(Advised { advice, level })
    }

    fn action(&self, input: &Input) -> Option<Action> {
        let shown = |p: &std::path::Path| p.display().to_string();
        Some(match input {
            Input::Read { path } | Input::List { path } | Input::Search { path, .. } => {
                Action::File(FileOp::Read(shown(path)))
            }
            Input::Write { path, .. } => Action::File(FileOp::Write(shown(path))),
            Input::Shell { command, .. } => Action::Shell(command.clone()),
            Input::Code { code, language, .. } => {
                Action::Shell(super::run::code_line(*language, code))
            }
            Input::Web { .. } => return None,
        })
    }

    /// The gate's decision, on record before anything happens (fail closed).
    fn evaluate(
        &self,
        host: Host,
        request: Request,
        asks_every_time: bool,
    ) -> Result<Decision, String> {
        let id = Uuid::now_v7().to_string();
        let mut rules = host.rules();
        if asks_every_time {
            rules.caution = CautionLevel::AskAlways;
        }
        let recorded = evaluate_and_record(host.store, &id, &request, &rules)
            .map_err(|_| messages::STORE_FAILED)?;
        Ok((*recorded).clone())
    }

    pub(super) fn ask(
        &self,
        host: Host,
        call: &Call,
        func: Func,
        input: Input,
        judged: Judged,
    ) -> Outcome {
        let mut state = self.state();
        // Under the lock the emergency stop closes requests with, so none slips past it.
        if host.runner.is_halted() {
            return denied(STOPPED_REQUEST);
        }
        if state.open.len() >= MAX_OPEN {
            return denied(messages::TOO_MANY_PENDING);
        }
        let pending_id = Uuid::now_v7().to_string();
        let sources = state.sources_of(&call.conversation_id);
        let asks_every_time = state.asks_every_time(&call.conversation_id);
        state.open.push(Pending {
            pending_id: pending_id.clone(),
            conversation_id: call.conversation_id.clone(),
            run_id: call.run_id.clone(),
            call_id: call.call_id.clone(),
            tool_key: func.key(),
            args: as_used(&call.args, &input),
            title: title(&input),
            target: target(&input),
            outside: sources.iter().any(is_outside),
            risk: judged.risk,
            advice: judged.advice,
            asks_every_time,
            waiting_since: now_ms(),
            func,
            input,
        });
        Outcome::AwaitingApproval { pending_id }
    }
}

/// The arguments for the card: a time limit over the cap shows as the cap.
fn as_used(args: &Value, input: &Input) -> Value {
    let mut shown = args.clone();
    if let Input::Shell { seconds, .. } = input {
        if let Some(limit) = shown.get_mut("timeoutSeconds") {
            *limit = (*seconds).into();
        }
    }
    shown
}

/// Lite Code's own "written" answers carry nothing from outside.
pub(super) fn is_outside(source: &ExternalSource) -> bool {
    *source != ExternalSource::ToolResult(Func::Write.key().into())
}

/// Who every tool call comes from.
pub(super) fn agent() -> Caller {
    Caller::new(
        ActorType::Agent,
        "builtin",
        &[Tool::Shell, Tool::FileRead, Tool::FileWrite],
    )
    .expect("an agent is not the user")
}

/// The agent's request, tainted by what the chat has read.
pub(super) fn request(func: Func, action: Action, sources: &[ExternalSource]) -> Request {
    // A program goes to its interpreter as one argument, never through `cmd`, so it is not read
    // the way `cmd` reads a line.
    let shell = match (func, SHELL) {
        (Func::Code, ShellKind::Cmd) => ShellKind::Pwsh,
        _ => SHELL,
    };
    let taint = TurnTaint::after(sources.to_vec());
    let request = Request::from_caller(agent(), action, taint).in_shell(shell);
    match func {
        Func::Code => request.as_program(),
        _ => request,
    }
}

/// One line for the user, with everything that could hide or reorder it spelled out.
fn title(input: &Input) -> String {
    let folder = |cwd: &Option<std::path::PathBuf>| match cwd {
        Some(cwd) => format!(" (ในโฟลเดอร์ {})", cwd.display()),
        None => String::new(),
    };
    let text = match input {
        Input::Read { path } => format!("อ่านไฟล์ {}", path.display()),
        Input::Write { path, .. } => format!("เขียนไฟล์ {}", path.display()),
        Input::List { path } => format!("ดูรายการในโฟลเดอร์ {}", path.display()),
        Input::Search { path, .. } => format!("ค้นในโฟลเดอร์ {}", path.display()),
        Input::Shell { command, cwd, .. } => format!("รันคำสั่ง {command}{}", folder(cwd)),
        Input::Web { url } => format!("เปิดหน้าเว็บ {url}"),
        Input::Code { cwd, .. } => format!("รันโปรแกรมที่โมเดลเขียน{}", folder(cwd)),
    };
    shown(&text)
}

/// The folder, file or address the call would act on, as resolved.
fn target(input: &Input) -> String {
    let path = match input {
        Input::Read { path }
        | Input::Write { path, .. }
        | Input::List { path }
        | Input::Search { path, .. } => Some(path),
        Input::Shell { cwd, .. } | Input::Code { cwd, .. } => cwd.as_ref(),
        Input::Web { url } => return shown(url),
    };
    path.map_or_else(String::new, |p| shown(&p.display().to_string()))
}

fn shown(text: &str) -> String {
    text.chars()
        .map(|c| match is_hidden_char(c) {
            true => format!("\\u{{{:04X}}}", u32::from(c)),
            false => c.to_string(),
        })
        .collect()
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
