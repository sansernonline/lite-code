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

/// Whether setup would mend what keeps the sandbox from running now.
pub fn setup_helps() -> bool {
    #[cfg(windows)]
    return windows::setup_helps();
    #[cfg(not(windows))]
    false
}

/// Why this program must not be given administrator rights for `step` ("setup" or "uninstall");
/// `None` when it may.
pub fn refusal_of(step: &str) -> Option<String> {
    #[cfg(windows)]
    return windows::unsafe_program(step);
    #[cfg(not(windows))]
    {
        let _ = step;
        None
    }
}

/// The remedy alone, for where the refusal is already on screen.
pub fn uninstall_way() -> Option<String> {
    refusal_of("uninstall")?;
    #[cfg(windows)]
    return Some(windows::UNINSTALL_WAY.to_string());
    #[cfg(not(windows))]
    None
}

/// This program by its real path.
pub fn program() -> std::io::Result<std::path::PathBuf> {
    #[cfg(windows)]
    return windows::program();
    #[cfg(not(windows))]
    std::env::current_exe()
}

/// The `sandbox setup` of `cli`, for the button in the app: Windows asks for administrator rights.
pub fn run_setup() -> std::io::Result<()> {
    #[cfg(windows)]
    return windows::setup();
    #[cfg(not(windows))]
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
pub(crate) mod tests;
