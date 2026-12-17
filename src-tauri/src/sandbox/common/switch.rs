//! FR-SBX-03: on by default; off only for one run after the user confirms the warning, and never
//! when the organisation forbids it.
use super::backend::Confinement;
use super::messages;

/// No default: it comes from the organisation policy file, so a missing policy cannot quietly let
/// the user turn the sandbox off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrgPolicy {
    UserMayDisable,
    AlwaysOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisableRefused {
    OrgLocked,
    NotConfirmed,
}

impl DisableRefused {
    pub fn message(self) -> &'static str {
        match self {
            Self::OrgLocked => messages::ORG_LOCKED,
            Self::NotConfirmed => messages::DISABLE_WARNING,
        }
    }
}

/// Lives in memory only, so a restart always starts with the sandbox on.
#[derive(Debug)]
pub struct SandboxSwitch {
    org: OrgPolicy,
    /// The pending request the waiver was confirmed for.
    waived_for: Option<String>,
}

impl SandboxSwitch {
    pub fn new(org: OrgPolicy) -> Self {
        Self {
            org,
            waived_for: None,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.waived_for.is_none()
    }

    /// Waives the sandbox for the command `pending_id` only.
    pub fn disable_once(&mut self, confirm: &str, pending_id: &str) -> Result<(), DisableRefused> {
        if self.org == OrgPolicy::AlwaysOn {
            return Err(DisableRefused::OrgLocked);
        }
        if confirm != messages::DISABLE_CONFIRM {
            return Err(DisableRefused::NotConfirmed);
        }
        self.waived_for = Some(pending_id.into());
        Ok(())
    }

    /// Called as the first thing of every run: the waiver is used up whatever happens next, and
    /// covers the run only when it is the command the user confirmed it for.
    pub fn take(&mut self, pending_id: &str) -> Confinement {
        if self.waived_for.take().as_deref() == Some(pending_id) {
            Confinement::WaivedOnce
        } else {
            Confinement::Enforced
        }
    }
}
