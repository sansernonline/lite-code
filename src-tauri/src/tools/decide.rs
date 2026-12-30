//! The user's answer to a pending request. The model has no way to reach this.
use super::command::Summary;
use super::engine::{denied, Answer, ApprovalPolicy, Approved, Call, Gate, Host, Outcome, Scope};
use super::messages;
use super::spec::Func;
use super::state::{Closed, Pending, Toolbox};
use crate::policy::ActorType;
use crate::proc::messages::STOPPED_REQUEST;
use crate::store::AuditEntry;
use serde_json::json;

fn call_of(pending: &Pending) -> Call {
    Call {
        conversation_id: pending.conversation_id.clone(),
        run_id: pending.run_id.clone(),
        call_id: pending.call_id.clone(),
        name: pending.func.name().into(),
        args: pending.args.clone(),
    }
}

impl Toolbox {
    #[cfg(test)]
    pub fn decide(
        &self,
        host: Host,
        pending_id: &str,
        answer: Answer,
        scope: Scope,
    ) -> Result<(Pending, Outcome), String> {
        self.decide_with(host, pending_id, answer, scope, || {})
    }

    /// The user's answer. The first one wins, and what runs is the call core stored.
    /// `taken` runs once the request is closed and before the call runs, which may take minutes.
    pub fn decide_with(
        &self,
        host: Host,
        pending_id: &str,
        answer: Answer,
        scope: Scope,
        taken: impl FnOnce(),
    ) -> Result<(Pending, Outcome), String> {
        let at = host.db().local_time().map_err(|_| messages::STORE_FAILED)?;
        let pending = self.take(pending_id, answer, scope, at)?;
        taken();
        // The request is closed now, so whatever fails from here is an outcome, not an error.
        let outcome = self
            .carry_out(host, &pending, answer, scope)
            .unwrap_or_else(|e| denied(messages::not_run(&e)));
        Ok((pending, outcome))
    }

    fn carry_out(
        &self,
        host: Host,
        pending: &Pending,
        answer: Answer,
        scope: Scope,
    ) -> Result<Outcome, String> {
        let verdict = match answer {
            Answer::Approve => "approved",
            Answer::Reject => "rejected",
        };
        self.record_decision(host, pending, verdict)?;
        if answer == Answer::Reject {
            return Ok(denied(messages::REJECTED));
        }
        if host.runner.is_halted() {
            return Ok(denied(STOPPED_REQUEST));
        }
        if self.is_off(host, &pending.conversation_id, pending.func.group())? {
            return Ok(denied(messages::TOOL_OFF));
        }
        self.remember(host, pending, scope)?;
        let call = call_of(pending);
        let approved = Approved {
            pending_id: pending.pending_id.clone(),
            by_user: true,
        };
        Ok(self.execute(host, &call, &pending.input, approved))
    }

    /// FR-TOOL-07: a new "always" reaches the requests already waiting. Each is judged again,
    /// oldest first and one at a time, since what one brings back can make the next ask. `taken`
    /// runs once a request is closed, `done` with what it brought back.
    pub fn judge_again(
        &self,
        host: Host,
        tool_key: &str,
        mut taken: impl FnMut(&Pending),
        mut done: impl FnMut(&Pending, Outcome),
    ) {
        let Some(func) = Func::parse(tool_key) else {
            return;
        };
        if self.policy_of(&host.db(), func) != ApprovalPolicy::AllowAlways {
            return;
        }
        let waiting = self.pending(None).into_iter().filter(|p| p.func == func);
        for pending in waiting {
            let Some((pending, call, approved)) = self.release(host, &pending) else {
                continue;
            };
            taken(&pending);
            let outcome = match self.record_decision(host, &pending, "allowed_by_setting") {
                Ok(()) => self.execute(host, &call, &pending.input, approved),
                Err(e) => denied(messages::not_run(&e)),
            };
            done(&pending, outcome);
        }
    }

    /// Takes the request off the queue if nothing asks about it any more. Anything that cannot be
    /// looked at keeps it waiting.
    fn release(&self, host: Host, pending: &Pending) -> Option<(Pending, Call, Approved)> {
        let chat = &pending.conversation_id;
        if self.is_off(host, chat, pending.func.group()).ok()? {
            return None;
        }
        let call = call_of(pending);
        let gate = self.gate(
            host,
            &call,
            pending.func,
            &pending.input,
            pending.advice.clone(),
        );
        let Gate::Go(mut approved) = gate.ok()?.ok()? else {
            return None;
        };
        let preflight = self.preflight(host, chat, &pending.input);
        if preflight.ok()?.is_some() {
            return None;
        }
        let at = host.db().local_time().ok()?;
        let mut state = self.state();
        // Under the lock the emergency stop closes requests with.
        if host.runner.is_halted() {
            return None;
        }
        let taken = state.close(&pending.pending_id, Closed::Approved(at))?;
        approved.pending_id = taken.pending_id.clone();
        Some((taken, call, approved))
    }

    fn take(&self, id: &str, answer: Answer, scope: Scope, at: String) -> Result<Pending, String> {
        let mut state = self.state();
        if let Some((_, why)) = state.closed.iter().find(|(closed, _)| closed == id) {
            return Err(match why {
                Closed::Approved(at) => messages::already_decided("อนุญาต", at),
                Closed::Rejected(at) => messages::already_decided("ไม่อนุญาต", at),
                Closed::Stopped => STOPPED_REQUEST.into(),
            });
        }
        let found = state.open.iter().find(|p| p.pending_id == id);
        let func = found.ok_or(messages::PENDING_NOT_FOUND)?.func;
        if answer == Answer::Approve {
            let is_always = matches!(scope, Scope::AlwaysForTool | Scope::AlwaysForPath);
            if is_always && func.changes() {
                return Err(messages::ALWAYS_REFUSED.into());
            }
            if scope == Scope::AlwaysForPath {
                return Err(messages::BAD_DECISION.into());
            }
        }
        let why = match answer {
            Answer::Approve => Closed::Approved(at),
            Answer::Reject => Closed::Rejected(at),
        };
        Ok(state.close(id, why).ok_or(messages::PENDING_NOT_FOUND)?)
    }

    pub(super) fn remember(
        &self,
        host: Host,
        pending: &Pending,
        scope: Scope,
    ) -> Result<(), String> {
        match scope {
            Scope::ThisRun => {
                let mut state = self.state();
                let id = (pending.conversation_id.as_str(), pending.run_id.as_str());
                self.allow_for_run(host, &mut state, id, pending.func)
            }
            Scope::AlwaysForTool => {
                self.set_policy(host, pending.func.key(), ApprovalPolicy::AllowAlways, None)
            }
            _ => Ok(()),
        }
    }

    fn record_decision(&self, host: Host, pending: &Pending, verdict: &str) -> Result<(), String> {
        let entry = AuditEntry {
            category: "other",
            actor_type: ActorType::User.as_str(),
            actor_ref: None,
            action: format!("tool_{verdict}"),
            target: Some(pending.title.clone()),
            result: if verdict == "rejected" {
                "rejected"
            } else {
                "ok"
            },
            command_request_id: Some(pending.pending_id.clone()),
            device_id: None,
            user_id: None,
            details: json!({ "tool": pending.tool_key }),
        };
        host.db()
            .append_audit(&entry)
            .map_err(|_| messages::STORE_FAILED)?;
        Ok(())
    }

    pub fn pending_one(&self, pending_id: &str) -> Result<Pending, String> {
        let mut open = self.pending(None).into_iter();
        let found = open.find(|p| p.pending_id == pending_id);
        Ok(found.ok_or(messages::PENDING_NOT_FOUND)?)
    }

    pub(super) fn summary(&self, conversation: Option<&str>) -> Summary {
        let open = self.pending(conversation);
        Summary {
            count: open.len(),
            oldest_waiting_since: open.first().map(|p| p.waiting_since),
            first: open.into_iter().next(),
        }
    }

    /// Open requests, the longest waiting first (FR-STAT-08).
    pub fn pending(&self, conversation: Option<&str>) -> Vec<Pending> {
        let state = self.state();
        let wanted = |p: &&Pending| conversation.is_none_or(|c| p.conversation_id == c);
        state.open.iter().filter(wanted).cloned().collect()
    }
}
