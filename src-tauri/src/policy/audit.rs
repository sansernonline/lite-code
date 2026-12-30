//! Audit records for every policy decision (FR-EXEC-15, BR-EXEC-060): full command, caller, risk,
//! approver, time and outcome. Storage, masking and the keyed chain live in `store::audit_log`.
use super::gate::{evaluate, Action, DecidedBy, Decision, DenyReason, Request, Verdict};
use super::rules::{Rule, RuleError};
use super::PolicyConfig;
use crate::store::{AuditEntry, AuditSink, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::ops::Deref;

/// `command_requests.outcome` (DATA-DICTIONARY enum `command_outcome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Failed,
    TimedOut,
    Killed,
    NotRun,
}

/// A decision that is already on record. Only [`evaluate_and_record`] makes one, so an executor
/// that takes it cannot run a command whose decision skipped the audit log.
#[derive(Debug)]
pub struct RecordedDecision {
    decision: Decision,
    audit_seq: i64,
}

impl RecordedDecision {
    pub fn audit_seq(&self) -> i64 {
        self.audit_seq
    }
}

impl Deref for RecordedDecision {
    type Target = Decision;

    fn deref(&self) -> &Decision {
        &self.decision
    }
}

/// Evaluates and records in one step. An audit write that fails returns the error, so the caller
/// never runs a command whose decision is not on record (fail closed).
pub fn evaluate_and_record(
    store: &dyn AuditSink,
    request_id: &str,
    req: &Request,
    config: &PolicyConfig,
) -> Result<RecordedDecision> {
    let decision = evaluate(req, config);
    let audit_seq = store.record_audit(&AuditEntry::for_decision(request_id, req, &decision))?;
    Ok(RecordedDecision {
        decision,
        audit_seq,
    })
}

impl AuditEntry {
    /// Written the moment the gate decides, before anything runs.
    pub fn for_decision(request_id: &str, req: &Request, d: &Decision) -> Self {
        let action = match (d.verdict, d.deny_reason) {
            (Verdict::Allow, _) => "auto_allowed",
            (Verdict::Ask, _) => "awaiting_approval",
            (Verdict::Deny, Some(DenyReason::ProtectedPath)) => "denied_protected_path",
            (Verdict::Deny, _) => "denied_policy",
        };
        let details = json!({
            "deterministicRisk": d.deterministic_risk,
            "brainRisk": d.brain_risk,
            "brainReason": d.brain_reason,
            "finalRisk": d.final_risk,
            "verdict": d.verdict,
            "decidedBy": d.decided_by,
            "decidingLayer": d.deciding_layer,
            "ruleId": d.rule_id,
            "hardDeny": d.hard_deny,
            "protected": d.protected,
            "originEscalated": d.origin_escalated,
            "originSources": d.origin_sources,
            "parseFailed": d.parse_failed,
            "opaque": d.opaque,
        });
        let result = if d.verdict == Verdict::Deny {
            "denied"
        } else {
            "ok"
        };
        Self::base(request_id, req, d, action.into(), result, details)
    }

    /// Written when the command ends or the user says no: who approved and how it ended.
    pub fn for_outcome(
        request_id: &str,
        req: &Request,
        d: &Decision,
        approver: DecidedBy,
        outcome: Outcome,
    ) -> Self {
        let result = match outcome {
            Outcome::Succeeded => "ok",
            Outcome::NotRun => "rejected",
            Outcome::Failed | Outcome::TimedOut | Outcome::Killed => "error",
        };
        let details =
            json!({ "finalRisk": d.final_risk, "decidedBy": approver, "outcome": outcome });
        let action = serde_json::to_value(outcome)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        Self::base(request_id, req, d, action, result, details)
    }

    /// BR-EXEC-090: switching a question off for a path or pattern is itself recorded.
    pub fn for_allow_rule(rule: &Rule, outcome: &std::result::Result<(), RuleError>) -> Self {
        let (result, code) = match outcome {
            Ok(()) => ("ok", None),
            Err(e) => ("denied", Some(e.code)),
        };
        Self {
            category: "approval_disabled",
            actor_type: "user",
            actor_ref: None,
            action: "allow_rule_add".into(),
            target: Some(serde_json::to_string(rule).unwrap_or_default()),
            result,
            command_request_id: None,
            device_id: None,
            user_id: None,
            details: json!({ "error": code }),
        }
    }

    fn base(
        request_id: &str,
        req: &Request,
        d: &Decision,
        action: String,
        result: &'static str,
        details: Value,
    ) -> Self {
        let category = match (req.action(), d.deny_reason) {
            (_, Some(DenyReason::ProtectedPath)) => "protected_path_block",
            (Action::File(_), _) => "file_access",
            (Action::Shell(_), _) => "command",
        };
        Self {
            category,
            actor_type: req.caller().actor().as_str(),
            actor_ref: req.caller().id().map(str::to_string),
            action,
            target: Some(req.action().describe()),
            result,
            command_request_id: Some(request_id.to_string()),
            device_id: None,
            user_id: None,
            details,
        }
    }
}
