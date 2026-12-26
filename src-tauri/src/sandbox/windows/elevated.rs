//! The admin copy of Lite Code that setup and uninstall start through UAC (`setup`), and the pipe
//! the owner's own process hands it the new password over. The admin copy makes the pipe, which
//! only the owner's account may open, so the password never sits in a file or a command line.
use super::ffi;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use std::{mem, ptr};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use zeroize::Zeroizing;

/// How long either side waits for the other before giving up.
const HANDOVER_LIMIT: Duration = Duration::from_secs(120);
const PIPE_ACCESS_INBOUND: u32 = 0x1;
const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x8;
const PASSWORD_MAX: u64 = 256;

/// This program again with `args`, through UAC; `ERROR_CANCELLED` when that was answered no.
pub fn start(args: &str) -> io::Result<OwnedHandle> {
    let exe = super::guard::program()?;
    let (verb, file, params) = (
        ffi::wide("runas"),
        ffi::wide(&exe.to_string_lossy()),
        ffi::wide(args),
    );
    // SAFETY: all-zero is an empty SHELLEXECUTEINFOW; the strings outlive the call.
    let mut info: SHELLEXECUTEINFOW = unsafe { mem::zeroed() };
    info.cbSize = mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    // SAFETY: `info` is filled in above; the handle is owned from here on.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        if info.hProcess.is_null() {
            return Err(io::Error::other("no admin process"));
        }
        Ok(OwnedHandle::from_raw_handle(info.hProcess))
    }
}

/// Writes `password` into the admin copy's pipe once it is there, while that copy still runs.
pub fn send(child: &OwnedHandle, pipe: &str, password: &str) -> io::Result<()> {
    let started = Instant::now();
    loop {
        if let Ok(mut end) = std::fs::OpenOptions::new().write(true).open(pipe) {
            return end.write_all(password.as_bytes());
        }
        // SAFETY: the process handle is open.
        let ended = unsafe { WaitForSingleObject(child.as_raw_handle(), 200) } == 0;
        if ended || started.elapsed() > HANDOVER_LIMIT {
            return Err(io::Error::other(
                "the admin step ended before it took the password",
            ));
        }
    }
}

pub fn wait(child: OwnedHandle) -> i32 {
    let mut code = 1;
    // SAFETY: the process handle is open.
    unsafe {
        WaitForSingleObject(child.as_raw_handle(), INFINITE);
        GetExitCodeProcess(child.as_raw_handle(), &mut code);
    }
    code as i32
}

/// The admin copy's side: a pipe only `owner` may open, read once.
pub fn receive(pipe: &str, owner: &str) -> io::Result<Zeroizing<String>> {
    let descriptor = Sddl::parse(&format!("D:P(A;;GA;;;{owner})"))?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    // SAFETY: the name and attributes outlive the call; the handle is owned right after.
    let handle = unsafe {
        CreateNamedPipeW(
            ffi::wide(pipe).as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            PASSWORD_MAX as u32,
            0,
            &attributes,
        )
    };
    if handle.is_null() || handle as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: just created and owned from here on.
    let end = File::from(unsafe { OwnedHandle::from_raw_handle(handle) });
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(read_once(end));
    });
    rx.recv_timeout(HANDOVER_LIMIT)
        .map_err(|_| io::Error::other("no password came from the owner's process"))?
}

fn read_once(end: File) -> io::Result<Zeroizing<String>> {
    // SAFETY: the pipe handle is open; a client that came first is accepted as well.
    unsafe { ConnectNamedPipe(end.as_raw_handle(), ptr::null_mut()) };
    let mut text = Zeroizing::new(String::new());
    end.take(PASSWORD_MAX).read_to_string(&mut text)?;
    Ok(text)
}

struct Sddl(*mut core::ffi::c_void);

impl Sddl {
    fn parse(text: &str) -> io::Result<Self> {
        let mut descriptor = ptr::null_mut();
        // SAFETY: the text is null-terminated; the descriptor is freed on drop.
        let ok = unsafe {
            ffi::ConvertStringSecurityDescriptorToSecurityDescriptorW(
                ffi::wide(text).as_ptr(),
                ffi::SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor))
    }
}

impl Drop for Sddl {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion.
        unsafe { ffi::LocalFree(self.0) };
    }
}
