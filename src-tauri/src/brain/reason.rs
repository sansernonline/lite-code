//! Why nothing from the model is used. A closed list: it goes to the store and the log, and never
//! carries what was said (TC-NFR-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    NoConnection,
    NoModel,
    /// The runtime would run it somewhere else, or cannot say where.
    NotLocal,
    Unreachable,
    HttpStatus,
    TooLarge,
    BadBody,
    OffSchema,
    Abstain,
    Timeout,
    /// Not asked: this computer has been slower than the wait time (D179).
    TooSlow,
    /// Not asked: the steps before it took the wait time.
    NoTime,
    /// More older turns than there is room for.
    OverBudget,
    /// Not asked: late twice in a row.
    Paused,
    /// Answered after the user turned it off.
    SwitchedOff,
    Cancelled,
}

impl Reason {
    pub fn code(self) -> &'static str {
        match self {
            Self::NoConnection => "no_connection",
            Self::NoModel => "no_model",
            Self::NotLocal => "not_local",
            Self::Unreachable => "unreachable",
            Self::HttpStatus => "http_status",
            Self::TooLarge => "too_large",
            Self::BadBody => "bad_body",
            Self::OffSchema => "off_schema",
            Self::Abstain => "abstain",
            Self::Timeout => "timeout",
            Self::TooSlow => "too_slow",
            Self::NoTime => "no_time",
            Self::OverBudget => "over_budget",
            Self::Paused => "paused",
            Self::SwitchedOff => "switched_off",
            Self::Cancelled => "cancelled",
        }
    }

    /// DATA-DICTIONARY enum `brain_fallback`, which is coarser.
    pub fn fallback(self) -> &'static str {
        match self {
            Self::Timeout | Self::TooSlow => "timeout",
            Self::OffSchema | Self::Abstain => "schema_invalid",
            _ => "error",
        }
    }

    /// The model answered, though not with something to use.
    pub fn is_answer(self) -> bool {
        matches!(
            self,
            Self::TooLarge | Self::BadBody | Self::OffSchema | Self::Abstain
        )
    }
}
