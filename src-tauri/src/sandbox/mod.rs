//! OS sandbox: the real security boundary for running commands (FR-SBX-01, CON-11, NFR-SEC-10).
//! Reading command text (`policy`) only lowers risk above it. This module holds the contract every
//! OS backend meets and the OS-independent layer around it; the Seatbelt, bubblewrap + seccomp +
//! Landlock and restricted-token backends are rows 6a–6c.
mod common;

pub use common::*;

/// No OS backend exists before rows 6a–6c, so the app starts read-only (FR-SBX-09).
pub fn platform_backend() -> Box<dyn SandboxBackend> {
    Box::new(NoBackend)
}

#[cfg(test)]
pub(crate) mod tests;
