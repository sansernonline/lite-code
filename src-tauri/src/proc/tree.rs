//! Starts a command as its own process tree and ends the whole tree (FR-EXEC-10, NFR-REL-06): a
//! Windows job object that kills on close, or a Unix process group. The tree is ended when the
//! command exits too, so nothing it started in the background outlives it (TC-EXEC-041).
use super::stop::Stop;
use crate::sandbox::{read_in_background, Run, AFTER_KILL};
use std::io;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How late a command's own exit may be noticed; a stop wakes the wait at once.
const POLL: Duration = Duration::from_millis(50);

#[derive(PartialEq)]
enum End {
    Exited,
    TimedOut,
    Stopped,
}

/// What every backend calls once it has wrapped the command in its sandbox.
pub fn run_tree(mut command: Command, deadline: Duration, stop: &Stop) -> io::Result<Run> {
    if stop.is_fired() {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, tree) = os::spawn(&mut command)?;
    stop.note_started(child.id());
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let end = wait_for_end(&mut child, Instant::now() + deadline, stop);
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

fn wait_for_end(child: &mut Child, deadline: Instant, stop: &Stop) -> io::Result<End> {
    loop {
        if child.try_wait()?.is_some() {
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
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn NtResumeProcess(process: Handle) -> i32;
    }

    pub struct Tree(Handle);

    /// The child starts suspended and runs only once it is in the job, so nothing it starts can
    /// get outside the tree.
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Tree)> {
        let tree = Tree::new()?;
        let mut child = command
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
            .spawn()?;
        let process = child.as_raw_handle();
        // SAFETY: both handles are open and owned here.
        let joined = unsafe { AssignProcessToJobObject(tree.0, process) } != 0;
        let failed = if joined {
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

    pub fn spawn(command: &mut Command) -> io::Result<(Child, Tree)> {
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
