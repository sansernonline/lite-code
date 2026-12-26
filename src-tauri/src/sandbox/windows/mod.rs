//! Windows backend (row 6a, D129). One-time setup with admin (`setup`) makes an offline local
//! user and WFP filters that block its every connection (`wfp`); a project folder is granted to
//! that user once and kept (`project`). Each run then needs no admin and changes no ACL: Lite Code
//! starts a runner as that user through Secondary Logon (`launch`), in a job object that ends the
//! whole tree, allows no breakaway and caps the process count; the runner runs the command with a
//! write-restricted token (`runner`, `token`). Names that appear during the run and that no ACL
//! can stop are renamed aside afterwards (`scan`).
mod account;
mod acl;
mod desktop;
mod elevated;
mod ffi;
mod guard;
mod journal;
mod launch;
mod project;
mod runner;
mod scan;
mod setup;
mod token;
mod wfp;

pub use guard::{program, unsafe_program, UNINSTALL_WAY};
pub use setup::{cli, setup};

/// Whether setup would mend what keeps the sandbox from running now.
pub fn setup_helps() -> bool {
    guard::setup_helps(&account::readiness())
}

use super::*;
use crate::proc::{run_tree, run_tree_suspended, Stop};
use std::collections::BTreeMap;
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{io, mem};

pub struct WindowsBackend;

impl WindowsBackend {
    /// The first backend of a process undoes what a Lite Code that died mid-run left behind.
    pub fn recovered() -> Self {
        static RECOVERED: std::sync::Once = std::sync::Once::new();
        RECOVERED.call_once(journal::recover);
        Self
    }
}

/// D105: a root this wide would let a run plant `.gitconfig`, a shell profile or an app's
/// settings for the user.
const BROAD_ROOT: &str = "ใช้โฟลเดอร์บ้าน โฟลเดอร์ที่ครอบโฟลเดอร์บ้าน โฟลเดอร์ AppData หรือรากไดรฟ์เป็นที่เขียนของกล่องจำกัดสิทธิ์ไม่ได้ — เลือกโฟลเดอร์โปรเจกต์แทน";
const TOO_DEEP: &str = "โฟลเดอร์ในโปรเจกต์ซ้อนลึกเกินกว่าที่กล่องจำกัดสิทธิ์ตรวจได้ — ย้ายหรือลบโฟลเดอร์นี้ก่อนรันคำสั่ง";

/// Builds, test runners and package managers start many processes; a fork bomb stops here.
const PROCESS_LIMIT: u32 = 64;
/// What Windows programs need to start; everything else (keys in the user's variables included)
/// stays outside.
const PASSED_ENV: [&str; 9] = [
    "SystemRoot",
    "windir",
    "SystemDrive",
    "ComSpec",
    "PATH",
    "PATHEXT",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
];
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

impl SandboxBackend for WindowsBackend {
    fn mechanism(&self) -> Option<Mechanism> {
        Some(Mechanism::RestrictedToken)
    }

    fn status(&self) -> SandboxStatus {
        match account::readiness() {
            account::Readiness::Ready(_) => SandboxStatus::Available,
            account::Readiness::NotSetUp => SandboxStatus::Unavailable {
                reason: account::NOT_SET_UP.into(),
                remedy: account::SET_UP_REMEDY.into(),
            },
            account::Readiness::FiltersGone => SandboxStatus::Unavailable {
                reason: account::FILTERS_GONE.into(),
                remedy: account::SET_UP_REMEDY.into(),
            },
            account::Readiness::SecondaryLogonOff => SandboxStatus::Unavailable {
                reason: account::LOGON_OFF.into(),
                remedy: account::LOGON_REMEDY.into(),
            },
        }
    }

    fn spawn_stoppable(
        &self,
        command: &CommandSpec,
        profile: &Profile,
        confinement: Confinement,
        stop: &Stop,
    ) -> io::Result<Run> {
        let mut child = command_of(&command.argv)?;
        child.current_dir(&command.cwd);
        let argv = command.argv.clone();
        start(
            (child, argv),
            profile,
            confinement,
            (command.deadline, stop),
        )
    }

    fn write_file(&self, path: &Path, text: &str, profile: &Profile) -> Result<(), WriteError> {
        refuse_broad_roots(&profile.write_roots.rules()).map_err(WriteError::Io)?;
        let real = profile
            .write_roots
            .check_own_write(path)
            .map_err(WriteError::Blocked)?;
        if has_other_names(&real).map_err(WriteError::Io)? {
            return Err(WriteError::Blocked(Blocked {
                kind: BlockKind::OutsideWriteRoots,
                target: path.display().to_string(),
            }));
        }
        crate::proc::write_checked(&real, text.as_bytes()).map_err(WriteError::Io)
    }

    fn probe(
        &self,
        steps: &[Step],
        profile: &Profile,
        confinement: Confinement,
    ) -> io::Result<Run> {
        #[cfg(test)]
        return tests::probe::run(steps, profile, confinement);
        #[cfg(not(test))]
        {
            let _ = (steps, profile, confinement);
            Err(io::ErrorKind::Unsupported.into())
        }
    }
}

/// Starts `child` under the run's confinement; the one-time waiver runs it as the user.
fn start(
    (mut child, argv): (Command, Vec<String>),
    profile: &Profile,
    confinement: Confinement,
    run: (std::time::Duration, &Stop),
) -> io::Result<Run> {
    let (deadline, stop) = run;
    if confinement == Confinement::WaivedOnce {
        child.envs(profile.sandbox_env());
        return run_tree(child, deadline, stop);
    }
    let rules = profile.write_roots.rules();
    refuse_broad_roots(&rules)?;
    let account = ready_account()?;
    let before = scan::suspects(&rules)?;
    refuse_too_deep(&before)?;
    project::ensure(&account, &rules, &mut |_| {})?;
    project::protect_existing(&account, &rules, &before)?;
    let cwd = child
        .get_current_dir()
        .map_or_else(std::env::current_dir, |d| Ok(d.to_path_buf()))?;
    let env = run_env(&account, profile);
    let started = launch::start(&account, (argv, &cwd), &rules.writable_roots, &env)?;
    let mut run = run_tree_suspended(started, deadline, stop, &|_, job| limit(job))?;
    run.blocked.extend(scan::quarantine_new(&rules, &before)?);
    Ok(run)
}

fn ready_account() -> io::Result<account::Account> {
    if let account::Readiness::Ready(account) = account::readiness() {
        return Ok(account);
    }
    match WindowsBackend.status() {
        SandboxStatus::Unavailable { reason, remedy } => {
            Err(io::Error::other(format!("{reason} — {remedy}")))
        }
        _ => Err(io::Error::other(account::NOT_SET_UP)),
    }
}

fn refuse_too_deep(found: &[scan::Suspect]) -> io::Result<()> {
    match found.iter().find(|s| s.kind == scan::Kind::TooDeep) {
        Some(deep) => {
            let message = format!("{TOO_DEEP}: {}", crate::fs::plain(&deep.path));
            Err(io::Error::new(io::ErrorKind::InvalidInput, message))
        }
        None => Ok(()),
    }
}

/// The owner's PATH and system variables, the run's own, and the sandbox user's profile folders
/// (its TEMP and APPDATA, which setup granted).
fn run_env(account: &account::Account, profile: &Profile) -> BTreeMap<String, String> {
    let home = account.profile.display().to_string();
    let local = format!("{home}\\AppData\\Local");
    let own = [
        ("USERPROFILE", home.clone()),
        ("APPDATA", format!("{home}\\AppData\\Roaming")),
        ("TEMP", format!("{local}\\Temp")),
        ("TMP", format!("{local}\\Temp")),
        ("LOCALAPPDATA", local),
        ("USERNAME", account.user.clone()),
    ];
    let mut env = passed_env();
    env.extend(profile.sandbox_env());
    env.extend(own.map(|(k, v)| (k.to_string(), v)));
    env
}

fn refuse_broad_roots(rules: &FsRules) -> io::Result<()> {
    let home = home().ok_or_else(|| io::Error::other(BROAD_ROOT))?;
    if rules.writable_roots.iter().any(|r| too_broad(r, &home)) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, BROAD_ROOT));
    }
    Ok(())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)?
        .canonicalize()
        .ok()
}

/// A drive root, the home folder, a folder holding it, or AppData (apps' settings and startup
/// items live there) outside the temp folder. Both paths are canonical.
fn too_broad(root: &Path, home: &Path) -> bool {
    let temp = std::env::temp_dir().canonicalize().ok();
    let in_temp = temp.is_some_and(|t| root.starts_with(&t) && root != t);
    let in_app_data = root.starts_with(home.join("AppData")) && !in_temp;
    root.parent().is_none() || home.starts_with(root) || in_app_data
}

fn passed_env() -> BTreeMap<String, String> {
    PASSED_ENV
        .iter()
        .filter_map(|name| Some((name.to_string(), std::env::var(name).ok()?)))
        .collect()
}

/// Kill on close and no breakaway (the default without BREAKAWAY_OK), a process cap, and no
/// reach into the user's desktop: clipboard, other windows, global atoms, system settings.
fn limit(job: ffi::Handle) -> io::Result<()> {
    let limits = ffi::ExtendedLimits {
        limit_flags: ffi::LIMIT_KILL_ON_JOB_CLOSE
            | ffi::LIMIT_ACTIVE_PROCESS
            | ffi::LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        active_process_limit: PROCESS_LIMIT,
        ..Default::default()
    };
    set_job(job, ffi::JOB_EXTENDED_LIMITS, &limits)?;
    set_job(job, ffi::JOB_BASIC_UI_RESTRICTIONS, &ffi::UI_RESTRICT_ALL)
}

fn set_job<T>(job: ffi::Handle, class: i32, info: &T) -> io::Result<()> {
    let len = mem::size_of::<T>() as u32;
    // SAFETY: `info` is the struct `class` expects and outlives the call.
    let ok = unsafe { ffi::SetInformationJobObject(job, class, (info as *const T).cast(), len) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A hard link's other name may be outside every root; the count is read on the opened file
/// itself, the link not followed.
fn has_other_names(real: &Path) -> io::Result<bool> {
    let file = match std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(real)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    Ok(link_count(&file)? > 1)
}

fn link_count(file: &File) -> io::Result<u32> {
    Ok(file_information(file)?.links)
}

fn file_information(file: &File) -> io::Result<ffi::FileInformation> {
    let mut info = ffi::FileInformation::default();
    // SAFETY: the handle is open for the call; `info` is the struct the call fills.
    if unsafe { ffi::GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

#[cfg(test)]
mod tests;
