//! Test backend. It runs steps on the real file system, enforces the profile with the common layer
//! the way an OS backend must, and records every spawn and every request that left the machine.
use super::backend::{
    Blocked, CommandSpec, Confinement, Mechanism, Run, SandboxBackend, SandboxStatus, Step,
    WriteError,
};
use super::profile::{Outbound, Profile};
use crate::proc::{run_tree, Stop};
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Mutex;

pub const REMEDY: &str = "ติดตั้ง bubblewrap แล้วเปิดแอปใหม่";

#[derive(Default)]
pub struct FakeBackend {
    unavailable: Option<String>,
    pub spawns: Mutex<Vec<Confinement>>,
    /// What the remote side received.
    pub wire: Mutex<Vec<Outbound>>,
}

impl FakeBackend {
    pub fn unavailable(reason: &str) -> Self {
        Self {
            unavailable: Some(reason.into()),
            ..Self::default()
        }
    }
}

impl SandboxBackend for FakeBackend {
    fn mechanism(&self) -> Option<Mechanism> {
        None
    }

    fn status(&self) -> SandboxStatus {
        match &self.unavailable {
            Some(reason) => SandboxStatus::Unavailable {
                reason: reason.clone(),
                remedy: REMEDY.into(),
            },
            None => SandboxStatus::Available,
        }
    }

    /// Runs the real program unconfined: the fake proves the layer around the backend, not the OS.
    fn spawn_stoppable(
        &self,
        command: &CommandSpec,
        profile: &Profile,
        confinement: Confinement,
        stop: &Stop,
    ) -> io::Result<Run> {
        self.spawns.lock().unwrap().push(confinement);
        run_tree(unconfined(command, profile)?, command.deadline, stop)
    }

    fn write_file(&self, path: &Path, text: &str, profile: &Profile) -> Result<(), WriteError> {
        profile.write_roots.write_own(path, text)
    }

    fn probe(
        &self,
        steps: &[Step],
        profile: &Profile,
        confinement: Confinement,
    ) -> io::Result<Run> {
        self.spawns.lock().unwrap().push(confinement);
        let enforced = confinement == Confinement::Enforced;
        let mut env = profile.sandbox_env();
        let mut run = Run::default();
        for step in steps {
            match step {
                Step::Write { path, text } => match writable(profile, path, enforced) {
                    Ok(real) => std::fs::write(real, text)?,
                    Err(b) => run.blocked.push(b),
                },
                Step::Link { link, target } => match writable(profile, link, enforced) {
                    Ok(real) => make_link(&real, target)?,
                    Err(b) => run.blocked.push(b),
                },
                Step::List(dir) => {
                    for entry in std::fs::read_dir(dir)? {
                        run.stdout += &format!("{}\n", entry?.file_name().to_string_lossy());
                    }
                }
                Step::SetEnv { name, value } => {
                    env.insert(name.clone(), value.clone());
                }
                Step::PrintEnv(name) => {
                    run.stdout += &format!("{}\n", env.get(name).cloned().unwrap_or_default());
                }
                Step::Connect {
                    host,
                    header,
                    from_env,
                } => {
                    let value = env.get(from_env).cloned().unwrap_or_default();
                    let request = Outbound::https(host, vec![(header.clone(), value)]);
                    let sent = if enforced {
                        profile.forward(&request)
                    } else {
                        Ok(request)
                    };
                    match sent {
                        Ok(sent) => {
                            run.stdout += &profile.mask(&echo(&sent));
                            self.wire.lock().unwrap().push(sent);
                        }
                        Err(b) => run.blocked.push(b),
                    }
                }
            }
        }
        Ok(run)
    }
}

fn unconfined(command: &CommandSpec, profile: &Profile) -> io::Result<process::Command> {
    let (program, args) = command
        .argv
        .split_first()
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut child = process::Command::new(program);
    child
        .args(args)
        .current_dir(&command.cwd)
        .envs(profile.sandbox_env());
    Ok(child)
}

fn writable(profile: &Profile, path: &Path, enforced: bool) -> Result<PathBuf, Blocked> {
    if enforced {
        profile.write_roots.check(path)
    } else {
        Ok(path.to_path_buf())
    }
}

/// The remote answers 200 and echoes the headers back: the worst case for FR-SBX-07.
fn echo(sent: &Outbound) -> String {
    let headers: Vec<String> = sent
        .headers
        .iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect();
    format!("200 {}\n", headers.join("; "))
}

#[cfg(unix)]
fn make_link(link: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// A junction for folders: unlike a symlink it needs no admin or Developer Mode.
#[cfg(windows)]
fn make_link(link: &Path, target: &Path) -> io::Result<()> {
    if !target.is_dir() {
        return std::os::windows::fs::symlink_file(target, link);
    }
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()?;
    if made.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&made.stderr).into_owned(),
        ))
    }
}
