use serde::Serialize;

/// FR-EXEC-04: four levels, ordered, so the final level is a plain `max` and can never go down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    ReadOnly,
    ReversibleChange,
    IrreversibleChange,
    Destructive,
}

impl RiskLevel {
    /// 1–4 as the UI and test cases name them.
    pub fn level(self) -> u8 {
        self as u8 + 1
    }

    /// 0–3 as `command_requests.*_risk` stores them (DATA-DICTIONARY 4.6.3).
    pub fn as_db(self) -> i64 {
        self as i64
    }

    /// FR-EXEC-13: one step up, capped at the top.
    pub fn escalated(self) -> Self {
        match self {
            Self::ReadOnly => Self::ReversibleChange,
            Self::ReversibleChange => Self::IrreversibleChange,
            Self::IrreversibleChange | Self::Destructive => Self::Destructive,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::ReversibleChange => "reversible_change",
            Self::IrreversibleChange => "irreversible_change",
            Self::Destructive => "destructive",
        }
    }
}
