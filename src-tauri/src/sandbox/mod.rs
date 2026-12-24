//! OS sandbox: the real security boundary for running commands (FR-SBX-01, CON-11, NFR-SEC-10).
//! Reading command text (`policy`) only lowers risk above it. This module holds the contract every
//! OS backend meets and the OS-independent layer around it; the Seatbelt, bubblewrap + seccomp +
//! Landlock and restricted-token backends are rows 6a–6c.
mod common;
#[cfg(windows)]
mod windows;

pub use common::*;

/// Windows has its backend (row 6a); macOS and Linux start read-only until rows 6b–6c (FR-SBX-09).
pub fn platform_backend() -> Box<dyn SandboxBackend> {
    #[cfg(windows)]
    return Box::new(windows::WindowsBackend::recovered());
    #[cfg(not(windows))]
    Box::new(NoBackend)
}

/// `lite-code sandbox setup | uninstall | grant <folder>` and the runner's own command line;
/// `None` when `args` are not a sandbox command (the app starts as usual).
pub fn cli(args: &[String]) -> Option<i32> {
    #[cfg(windows)]
    return windows::cli(args);
    #[cfg(not(windows))]
    {
        let _ = args;
        None
    }
}

#[cfg(test)]
pub(crate) mod tests;
