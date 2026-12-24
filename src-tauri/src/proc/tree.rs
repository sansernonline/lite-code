//! Starts a command as its own process tree and ends the whole tree (FR-EXEC-10, NFR-REL-06): a
//! Windows job object that kills on close, or a Unix process group. The tree is ended when the
//! command exits too, so nothing it started in the background outlives it (TC-EXEC-041).
use super::stop::Stop;
use crate::sandbox::{read_in_background, Run, AFTER_KILL};
use std::io;
#[cfg(windows)]
use std::os::windows::io::RawHandle;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How late a command's own exit may be noticed; a stop wakes the wait at once.
const POLL: Duration = Duration::from_millis(50);

#[derive(PartialEq)]
enum End {
    Exited,
    TimedOut,
    Stopped,
}

/// Called with the suspended child's process handle and its job, before the child runs.
#[cfg(windows)]
pub type Confine<'a> = &'a dyn Fn(RawHandle, RawHandle) -> io::Result<()>;

/// What every backend calls once it has wrapped the command in its sandbox.
pub fn run_tree(command: Command, deadline: Duration, stop: &Stop) -> io::Result<Run> {
    start(command, deadline, stop, None)
}

/// `run_tree` for a backend that confines the child before it runs (Windows: its token, row 6a).
#[cfg(windows)]
pub fn run_tree_confined(
    command: Command,
    deadline: Duration,
    stop: &Stop,
    confine: Confine,
) -> io::Result<Run> {
    start(command, deadline, stop, Some(confine))
}

/// A child another API started suspended (Windows: `CreateProcessWithLogonW`, row 6a), with the
/// read ends of its output pipes.
#[cfg(windows)]
pub struct Suspended {
    pub process: std::os::windows::io::OwnedHandle,
    pub thread: std::os::windows::io::OwnedHandle,
    pub pid: u32,
    pub stdout: std::fs::File,
    pub stderr: std::fs::File,
}

/// `run_tree_confined` for a child that is already made: joined to a new job, confined, resumed.
#[cfg(windows)]
pub fn run_tree_suspended(
    child: Suspended,
    deadline: Duration,
    stop: &Stop,
    confine: Confine,
) -> io::Result<Run> {
    use std::os::windows::io::AsRawHandle;
    let tree = os::adopt(&child, confine)?;
    stop.note_started(child.pid);
    let stdout = read_in_background(Some(child.stdout));
    let stderr = read_in_background(Some(child.stderr));
    let process = child.process.as_raw_handle();
    let end = wait_for_end(
        || Ok(os::has_ended(process)),
        Instant::now() + deadline,
        stop,
    );
    stop.note_killed(tree.kill());
    let end = end?;
    Ok(Run {
        exit_code: os::exit_code(process).filter(|_| end == End::Exited),
        stdout: stdout.recv_timeout(AFTER_KILL).unwrap_or_default(),
        stderr: stderr.recv_timeout(AFTER_KILL).unwrap_or_default(),
        timed_out: end == End::TimedOut,
        blocked: Vec::new(),
    })
}

#[cfg(windows)]
type Hook<'a> = Option<Confine<'a>>;
#[cfg(unix)]
type Hook<'a> = Option<&'a ()>;

fn start(mut command: Command, deadline: Duration, stop: &Stop, hook: Hook) -> io::Result<Run> {
    if stop.is_fired() {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, tree) = os::spawn(&mut command, hook)?;
    stop.note_started(child.id());
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let exited = || child.try_wait().map(|status| status.is_some());
    let end = wait_for_end(exited, Instant::now() + deadline, stop);
    stop.note_killed(tree.kill());
    let status = child.wait()?;
    let end = end?;
    Ok(Run {
        exit_code: status.code().filter(|_| end == End::Exited),
        stdout: stdout.recv_timeout(AFTER_KILL).unwrap_or_default(),
        stderr: stderr.recv_timeout(AFTER_KILL).unwrap_or_default(),
        timed_out: end == End::TimedOut,
        blocked: Vec::new(),
    })
}

fn wait_for_end(
    mut exited: impl FnMut() -> io::Result<bool>,
    deadline: Instant,
    stop: &Stop,
) -> io::Result<End> {
    loop {
        if exited()? {
            return Ok(End::Exited);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(End::TimedOut);
        }
        if stop.wait(left.min(POLL)) {
            return Ok(End::Stopped);
        }
    }
}

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};
    use std::{io, mem, ptr};

    type Handle = *mut c_void;
    const CREATE_SUSPENDED: u32 = 0x4;
    /// A GUI app's commands must not flash a console window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const BASIC_ACCOUNTING: i32 = 1;
    const EXTENDED_LIMITS: i32 = 9;
    /// TerminateJobObject returns before every process is gone; wait this long for the last.
    const SETTLE: Duration = Duration::from_millis(500);

    /// JOBOBJECT_EXTENDED_LIMIT_INFORMATION.
    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        user_time_limits: [i64; 2],
        limit_flags: u32,
        working_set: [usize; 2],
        active_process_limit: u32,
        affinity: usize,
        priority_and_scheduling: [u32; 2],
        io_counters: [u64; 6],
        memory: [usize; 4],
    }

    /// JOBOBJECT_BASIC_ACCOUNTING_INFORMATION.
    #[repr(C)]
    #[derive(Default)]
    struct Accounting {
        times: [i64; 4],
        page_faults: u32,
        total_processes: u32,
        active_processes: u32,
        terminated_processes: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
        fn QueryInformationJobObject(
            job: Handle,
            class: i32,
            info: *mut c_void,
            len: u32,
            returned: *mut u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn ResumeThread(thread: Handle) -> u32;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
        fn TerminateProcess(process: Handle, code: u32) -> i32;
    }

    /// Joins `child` to a new job, confines it and lets it run; ends it if any step fails.
    pub fn adopt(child: &super::Suspended, confine: super::Confine) -> io::Result<Tree> {
        let tree = Tree::new()?;
        let (process, thread) = (child.process.as_raw_handle(), child.thread.as_raw_handle());
        // SAFETY: both handles are open and owned by `child`.
        let joined = unsafe { AssignProcessToJobObject(tree.0, process) } != 0;
        let result = if joined {
            confine(process, tree.0)
        } else {
            Err(io::Error::last_os_error())
        };
        // SAFETY: as above; the thread was created suspended once.
        let resumed = result.and_then(|()| match unsafe { ResumeThread(thread) } {
            u32::MAX => Err(io::Error::last_os_error()),
            _ => Ok(()),
        });
        if let Err(e) = resumed {
            // SAFETY: as above.
            unsafe { TerminateProcess(process, 1) };
            return Err(e);
        }
        Ok(tree)
    }

    pub fn has_ended(process: Handle) -> bool {
        // SAFETY: the handle is open; a zero wait only reads its state.
        unsafe { WaitForSingleObject(process, 0) == 0 }
    }

    pub fn exit_code(process: Handle) -> Option<i32> {
        let mut code = 0;
        // SAFETY: the handle is open.
        (unsafe { GetExitCodeProcess(process, &mut code) } != 0).then_some(code as i32)
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn NtResumeProcess(process: Handle) -> i32;
    }

    pub struct Tree(Handle);

    /// The child starts suspended and runs only once it is in the job, so nothing it starts can
    /// get outside the tree.
    pub fn spawn(command: &mut Command, hook: super::Hook) -> io::Result<(Child, Tree)> {
        let tree = Tree::new()?;
        let mut child = command
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
            .spawn()?;
        let process = child.as_raw_handle();
        // SAFETY: both handles are open and owned here.
        let joined = unsafe { AssignProcessToJobObject(tree.0, process) } != 0;
        let confined = match (joined, hook) {
            (true, Some(confine)) => confine(process, tree.0).err(),
            _ => None,
        };
        let failed = if let Some(error) = confined {
            Some(error)
        } else if joined {
            // SAFETY: as above; the call only resumes the suspended child.
            let status = unsafe { NtResumeProcess(process) };
            (status < 0).then(|| io::Error::other(format!("NtResumeProcess {status:#x}")))
        } else {
            Some(io::Error::last_os_error())
        };
        if let Some(error) = failed {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok((child, tree))
    }

    impl Tree {
        fn new() -> io::Result<Self> {
            // SAFETY: null attributes and name ask for an anonymous job with default security.
            let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let tree = Self(job);
            let limits = ExtendedLimits {
                limit_flags: KILL_ON_JOB_CLOSE,
                ..ExtendedLimits::default()
            };
            let len = mem::size_of::<ExtendedLimits>() as u32;
            // SAFETY: `limits` is the struct `EXTENDED_LIMITS` expects and outlives the call.
            let info = (&limits as *const ExtendedLimits).cast();
            if unsafe { SetInformationJobObject(job, EXTENDED_LIMITS, info, len) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(tree)
        }

        /// Ends every process in the tree; returns how many were still alive.
        pub fn kill(&self) -> usize {
            let alive = self.alive();
            // SAFETY: the job handle is open until drop.
            unsafe { TerminateJobObject(self.0, 1) };
            let end = Instant::now() + SETTLE;
            while self.alive() > 0 && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(10));
            }
            alive
        }

        fn alive(&self) -> usize {
            let mut info = Accounting::default();
            let len = mem::size_of::<Accounting>() as u32;
            let out = (&mut info as *mut Accounting).cast();
            // SAFETY: `info` is the struct `BASIC_ACCOUNTING` fills and outlives the call.
            let ok = unsafe {
                QueryInformationJobObject(self.0, BASIC_ACCOUNTING, out, len, ptr::null_mut())
            };
            if ok == 0 {
                return 0;
            }
            info.active_processes as usize
        }
    }

    impl Drop for Tree {
        /// Closing the last handle kills whatever is left (KILL_ON_JOB_CLOSE), even on a panic.
        fn drop(&mut self) {
            // SAFETY: the handle is open and closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(unix)]
mod os {
    use std::io;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    const SIGKILL: i32 = 9;

    extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }

    /// The process group the child leads. A process that leaves the group (`setsid`) is the
    /// sandbox backend's to contain (rows 6a–6b: pid namespace, die-with-parent).
    pub struct Tree(i32);

    pub fn spawn(command: &mut Command, _: super::Hook) -> io::Result<(Child, Tree)> {
        let child = command.process_group(0).spawn()?;
        let group = child.id() as i32;
        Ok((child, Tree(group)))
    }

    impl Tree {
        /// Ends the whole group; returns 1 when it still had a live process, else 0.
        pub fn kill(&self) -> usize {
            // SAFETY: a negative pid names this tree's process group; signal 0 only checks it.
            let alive = unsafe { kill(-self.0, 0) } == 0;
            // SAFETY: as above.
            unsafe { kill(-self.0, SIGKILL) };
            usize::from(alive)
        }
    }
}
