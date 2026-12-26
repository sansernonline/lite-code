//! API-SPEC 4.4 `pending:created` and `pending:resolved`.
use super::engine::{Answer, Outcome};
use super::spec::Func;
use super::state::Pending;
use crate::policy::ActorType;
use crate::store::{AuditEntry, Store};
use serde_json::{json, Value};
use std::sync::Mutex;

pub(super) fn created(pending: &Pending) -> Value {
    let kind = match pending.func {
        Func::Write => "write_approval",
        _ => "command_approval",
    };
    json!({
        "pendingId": pending.pending_id,
        "workItemId": pending.conversation_id,
        "kind": kind,
        "risk": pending.risk,
    })
}

pub(super) fn resolved(pending_id: &str, answer: Answer) -> Value {
    let resolution = match answer {
        Answer::Approve => "approved",
        Answer::Reject => "rejected",
    };
    json!({ "pendingId": pending_id, "resolution": resolution })
}

/// What a request brought back when core released it itself; no click is waiting for it.
pub(super) fn outcome(pending_id: &str, outcome: &Outcome) -> Value {
    json!({ "pendingId": pending_id, "outcome": outcome })
}

/// API-SPEC `grant:expired`: the grant expired or was revoked.
pub(super) const GRANT_ENDED: &str = "grant:expired";

pub(super) fn grant_ended(grant_id: &str) -> Value {
    json!({ "grantId": grant_id })
}

/// One audit row and one event for each request the emergency stop cancelled.
pub fn report_cancelled(
    store: Option<&Mutex<Store>>,
    cancelled: &[Pending],
    emit: impl Fn(&str, Value),
) {
    for pending in cancelled {
        let entry = AuditEntry {
            category: "emergency_stop",
            actor_type: ActorType::User.as_str(),
            actor_ref: None,
            action: "pending_cancelled".into(),
            target: Some(pending.title.clone()),
            result: "denied",
            command_request_id: Some(pending.pending_id.clone()),
            device_id: None,
            user_id: None,
            details: json!({ "tool": pending.tool_key }),
        };
        // The stop has happened already: a failed row must not hide it from the screen.
        if let Some(store) = store {
            let _ = store
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .append_audit(&entry);
        }
        let event = json!({ "pendingId": pending.pending_id, "resolution": "cancelled" });
        emit("pending:resolved", event);
    }
}
