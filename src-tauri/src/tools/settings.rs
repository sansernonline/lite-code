//! What the user has switched and allowed: policies, per-chat switches and the tool list.
use super::engine::{ApprovalPolicy, Host};
use super::messages;
use super::spec::{Func, Group};
use super::state::{State, Toolbox};
use crate::fs::ModelMode;
use crate::policy::ActorType;
use crate::proc::messages::STOPPED_REQUEST;
use crate::store::{AuditEntry, Store};
use serde_json::{json, Value};

impl Toolbox {
    /// FR-TOOL-06, 07. `run` is the conversation and run `allow_this_run` is for.
    pub fn set_policy(
        &self,
        host: Host,
        tool_key: &str,
        policy: ApprovalPolicy,
        run: Option<(&str, &str)>,
    ) -> Result<(), String> {
        let func = Func::parse(tool_key).ok_or(messages::UNKNOWN_TOOL)?;
        if func.changes() {
            match policy {
                ApprovalPolicy::AllowAlways => return Err(messages::ALWAYS_REFUSED.into()),
                // For these, "this run" comes only from the card of a real request.
                ApprovalPolicy::AllowThisRun => return Err(messages::RUN_NEEDS_REQUEST.into()),
                ApprovalPolicy::AskEvery => {}
            }
        }
        let run = match policy {
            ApprovalPolicy::AllowThisRun => Some(run.ok_or(messages::NEEDS_RUN)?),
            _ => None,
        };
        let entry = policy_entry(func, policy);
        host.db()
            .append_audit(&entry)
            .map_err(|_| messages::STORE_FAILED)?;
        let store = |value| {
            host.db()
                .set_tool_policy(func.key(), value)
                .map_err(|_| messages::STORE_FAILED)
        };
        match policy {
            ApprovalPolicy::AllowAlways => store("allow_always")?,
            ApprovalPolicy::AskEvery => {
                store("ask_every")?;
                self.state().forget_allowed(func);
            }
            ApprovalPolicy::AllowThisRun => {}
        }
        if let Some((conversation, run)) = run {
            // A stored "always" would outlast the run the user just limited it to.
            let stored = host
                .db()
                .tool_policy(func.key())
                .map_err(|_| messages::STORE_FAILED)?;
            if stored.as_deref() == Some("allow_always") {
                store("ask_every")?;
            }
            let mut state = self.state();
            self.allow_for_run(host, &mut state, (conversation, run), func)?;
        }
        Ok(())
    }

    /// The caller holds the state lock the emergency stop clears allowances under, so one added
    /// here is either refused or cleared.
    pub(super) fn allow_for_run(
        &self,
        host: Host,
        state: &mut State,
        (conversation, run): (&str, &str),
        func: Func,
    ) -> Result<(), String> {
        if host.runner.is_halted() {
            return Err(STOPPED_REQUEST.into());
        }
        let run = state.run(conversation, run, &self.checkpoints);
        run.allowed.insert(func);
        Ok(())
    }

    /// What applies now. Reads need no question by default; a stored "always" is never honoured
    /// for a tool that writes or runs, whatever the file says.
    pub fn policy_of(&self, store: &Store, func: Func) -> ApprovalPolicy {
        match store.tool_policy(func.key()) {
            Ok(Some(p)) if p == "allow_always" && !func.changes() => ApprovalPolicy::AllowAlways,
            Ok(None) if func.only_reads() => ApprovalPolicy::AllowAlways,
            _ => ApprovalPolicy::AskEvery,
        }
    }

    pub(super) fn is_off(
        &self,
        host: Host,
        conversation: &str,
        group: Group,
    ) -> Result<bool, String> {
        let off = host
            .db()
            .disabled_tools(conversation)
            .map_err(|_| messages::STORE_FAILED)?;
        Ok(off.iter().any(|key| key == group.key()))
    }

    pub(super) fn is_planning(&self, host: Host, run_id: &str) -> Result<bool, String> {
        let found = host.db().is_planning_turn(run_id);
        Ok(found.map_err(|_| messages::STORE_FAILED)?)
    }

    pub(super) fn has_chat(&self, host: Host, conversation: &str) -> Result<bool, String> {
        let found = host.db().conversation_local_only(conversation);
        Ok(found.map_err(|_| messages::STORE_FAILED)?.is_some())
    }

    /// The chat's workspace mode; local-only when it cannot be read.
    pub(super) fn mode(&self, host: Host, conversation: &str) -> ModelMode {
        match host.db().conversation_local_only(conversation) {
            Ok(Some(false)) => ModelMode::Any,
            _ => ModelMode::LocalOnly,
        }
    }

    /// The four tools, their functions with the policy in force, and the schema tokens of the
    /// ones switched on.
    pub(super) fn list_tools(
        &self,
        host: Host,
        conversation: Option<&str>,
    ) -> Result<Value, String> {
        let mut tools = Vec::new();
        let mut total = 0;
        for group in Group::ALL {
            let is_on = match conversation {
                Some(c) => !self.is_off(host, c, group)?,
                None => true,
            };
            let tokens = group.schema_tokens();
            total += if is_on { tokens } else { 0 };
            let store = host.db();
            let functions: Vec<Value> = group
                .functions()
                .map(|f| {
                    let mut function = f.schema();
                    function["toolKey"] = f.key().into();
                    function["policy"] = json!(self.policy_of(&store, f));
                    function["changes"] = f.changes().into();
                    function
                })
                .collect();
            tools.push(json!({
                "toolKey": group.key(),
                "enabled": is_on,
                "schemaTokens": tokens,
                "functions": functions,
            }));
        }
        Ok(json!({
            "tools": tools,
            "toolSchemaTokens": total,
            "sandbox": self.backend.status(),
        }))
    }

    /// The schema tokens of what stays on in this chat (FR-TOOL-11).
    pub(super) fn set_thread_tool(
        &self,
        host: Host,
        conversation: &str,
        tool_key: &str,
        is_on: bool,
    ) -> Result<usize, String> {
        let group = Group::parse(tool_key).ok_or(messages::UNKNOWN_TOOL)?;
        if !self.has_chat(host, conversation)? {
            return Err(messages::UNKNOWN_CHAT.into());
        }
        host.db()
            .set_thread_tool(conversation, group.key(), is_on)
            .map_err(|_| messages::STORE_FAILED)?;
        let mut tokens = 0;
        for group in Group::ALL {
            if !self.is_off(host, conversation, group)? {
                tokens += group.schema_tokens();
            }
        }
        Ok(tokens)
    }
}

fn policy_entry(func: Func, policy: ApprovalPolicy) -> AuditEntry {
    AuditEntry {
        category: "policy_change",
        actor_type: ActorType::User.as_str(),
        actor_ref: None,
        action: "tool_policy_set".into(),
        target: Some(func.key().into()),
        result: "ok",
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: json!({ "policy": policy }),
    }
}
