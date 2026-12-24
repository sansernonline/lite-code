//! Starts the runner (`runner`) as the sandbox user through Secondary Logon, suspended, with the
//! run's output pipes as its standard handles; `proc::run_tree_suspended` then puts it in a job
//! and lets it run. No admin is needed: the sandbox user's password is enough.
use super::account::{self, Account};
use super::desktop;
use super::ffi;
use super::runner::{self, Spec};
use crate::proc::Suspended;
use std::collections::BTreeMap;
use std::fs::File;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::{io, mem, ptr};
use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessWithLogonW, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    LOGON_WITH_PROFILE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};
use zeroize::Zeroizing;

/// Starts `argv` in `cwd` as the sandbox user with exactly `env`, able to write `roots`.
pub fn start(
    account: &Account,
    (argv, cwd): (Vec<String>, &Path),
    roots: &[PathBuf],
    env: &BTreeMap<String, String>,
) -> io::Result<Suspended> {
    let spec = Spec {
        argv,
        cwd: cwd.to_path_buf(),
        roots: roots.to_vec(),
    };
    runner::refuse_network_paths(&spec)?;
    check_env(env)?;
    let exe = runner_program()?;
    let line = format!("\"{}\" sandbox run", exe.display());
    let mut env = env.clone();
    env.insert(runner::SPEC_VAR.into(), runner::encode(&spec)?);
    let (out_read, out_write) = pipe()?;
    let (err_read, err_write) = pipe()?;
    let null = File::open("NUL")?;
    inheritable(null.as_raw_handle())?;
    let mut startup: STARTUPINFOW = unsafe_zeroed();
    startup.cb = mem::size_of::<STARTUPINFOW>() as u32;
    let mut desktop = ffi::wide(&desktop::for_sandbox(&account.sid)?);
    startup.lpDesktop = desktop.as_mut_ptr();
    startup.dwFlags = STARTF_USESTDHANDLES;
    startup.hStdInput = null.as_raw_handle();
    startup.hStdOutput = out_write.as_raw_handle();
    startup.hStdError = err_write.as_raw_handle();
    let mut info: PROCESS_INFORMATION = unsafe_zeroed();
    let password = Zeroizing::new(ffi::wide(&account::password()?));
    let mut line = ffi::wide(&line);
    let block = environment_block(&env);
    let cwd = ffi::wide(&cwd.to_string_lossy());
    // SAFETY: every string is null-terminated and outlives the call; `info` receives two handles
    // closed by `OwnedHandle`.
    let ok = unsafe {
        CreateProcessWithLogonW(
            ffi::wide(&account.user).as_ptr(),
            ffi::wide(".").as_ptr(),
            password.as_ptr(),
            LOGON_WITH_PROFILE,
            ffi::wide(&exe.to_string_lossy()).as_ptr(),
            line.as_mut_ptr(),
            CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            block.as_ptr().cast(),
            cwd.as_ptr(),
            &startup,
            &mut info,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both handles were just returned to this process and are owned from here on.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(info.hProcess),
            OwnedHandle::from_raw_handle(info.hThread),
        )
    };
    Ok(Suspended {
        process,
        thread,
        pid: info.dwProcessId,
        stdout: File::from(out_read),
        stderr: File::from(err_read),
    })
}

/// Lite Code itself in the app; in unit tests the app binary in the nearest folder above the test
/// (`deps/` up to cargo 1.96, `build/<package>/<hash>/out/` in 1.100).
fn runner_program() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if cfg!(not(test)) {
        return Ok(exe);
    }
    exe.ancestors()
        .skip(1)
        .map(|folder| folder.join("lite-code.exe"))
        .find(|app| app.is_file())
        .ok_or_else(|| io::Error::other("lite-code.exe is not built above the tests"))
}

/// (read end, write end); only the write end is handed down.
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: ptr::null_mut(),
        bInheritHandle: 1,
    };
    let (mut read, mut write): (HANDLE, HANDLE) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: both handles are owned right after the call.
    if unsafe { CreatePipe(&mut read, &mut write, &attributes, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above.
    let (read, write) = unsafe {
        (
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        )
    };
    // SAFETY: the handle is open.
    if unsafe { SetHandleInformation(read.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((read, write))
}

fn inheritable(handle: HANDLE) -> io::Result<()> {
    // SAFETY: the handle is open.
    if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A name with `=` or a NUL anywhere would let one variable set or hide another in the block.
pub(super) fn check_env(env: &BTreeMap<String, String>) -> io::Result<()> {
    let bad_name = |k: &String| k.is_empty() || k.contains(['=', '\0']);
    match env.iter().find(|(k, v)| bad_name(k) || v.contains('\0')) {
        Some((name, _)) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("environment variable refused: {name:?}"),
        )),
        None => Ok(()),
    }
}

/// `NAME=value\0…\0\0`, sorted by name as Windows expects.
fn environment_block(env: &BTreeMap<String, String>) -> Vec<u16> {
    let mut block: Vec<u16> = env
        .iter()
        .flat_map(|(k, v)| format!("{k}={v}\0").encode_utf16().collect::<Vec<_>>())
        .collect();
    block.push(0);
    block
}

fn unsafe_zeroed<T>() -> T {
    // SAFETY: used only for plain C structs where all-zero is a valid empty value.
    unsafe { mem::zeroed() }
}
