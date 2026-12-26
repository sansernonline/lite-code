//! `lite-code sandbox setup` and `lite-code sandbox uninstall` (D129): the only steps that need
//! admin, run once. Started without admin, the command asks for it through UAC and shows what the
//! admin copy did. Setup again is safe: it resets the password and remakes the filters.
//!
//! Setup: the local user `LiteCodeSandbox` (random password sealed with the owner's DPAPI key,
//! never expiring, hidden from the sign-in screen, no sign-in over the network, Remote Desktop,
//! as a batch job or a service), its profile, the profile write SID on it (its TEMP and APPDATA),
//! read and run on Lite Code's own program file, the shared folder in ProgramData, and the WFP
//! filters (`wfp`). Uninstall takes all of it off again, with every project grant (`project`).
use super::account::{self, Account};
use super::acl::{self, Reach, MODIFY, READ_EXECUTE};
use super::ffi::{self, GRANT_ACCESS};
use super::journal::Change;
use super::{elevated, guard, project, runner, wfp};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::ptr;
use windows_sys::Win32::NetworkManagement::NetManagement::*;
use windows_sys::Win32::Security::Authentication::Identity::*;
use windows_sys::Win32::System::Registry::*;

const HIDDEN_USERS: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\SpecialAccounts\UserList";
const PROFILE_LIST: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
/// Every sign-in but the interactive one Secondary Logon uses.
const DENIED_RIGHTS: [&str; 4] = [
    "SeDenyNetworkLogonRight",
    "SeDenyRemoteInteractiveLogonRight",
    "SeDenyBatchLogonRight",
    "SeDenyServiceLogonRight",
];
const USER_EXISTS: u32 = 2224;
const NO_SUCH_USER: u32 = 2221;
const ALREADY_EXISTS: i32 = 0x8007_00B7_u32 as i32;
const NO_LOG: &str = "ขั้นผู้ดูแลจบโดยไม่บอกผล";
const USAGE: &str = "ใช้: lite-code sandbox setup | uninstall | grant <โฟลเดอร์>";

/// Handles `lite-code sandbox …`; `None` for any other command line.
pub fn cli(args: &[String]) -> Option<i32> {
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let code = match words.as_slice() {
        ["sandbox", "run"] => return Some(runner::main()),
        ["sandbox", "setup"] => report(setup()),
        ["sandbox", "uninstall"] => report(uninstall()),
        ["sandbox", "admin", step, "--for", owner, "--pipe", pipe, "--log", log] => {
            admin_step(step, Caller { owner, pipe }, Path::new(log))
        }
        ["sandbox", "grant", folder] => report(grant(Path::new(folder))),
        ["sandbox", ..] => {
            say(USAGE);
            2
        }
        _ => return None,
    };
    Some(code)
}

fn say(line: &str) {
    attach_console();
    let _ = writeln!(io::stdout(), "{line}");
}

fn report(result: io::Result<()>) -> i32 {
    match result {
        Ok(()) => {
            say("เสร็จ");
            0
        }
        Err(e) => {
            say(&format!("ไม่สำเร็จ: {e}"));
            1
        }
    }
}

fn attach_console() {
    // SAFETY: plain call; fails harmlessly when there is no parent console or one is attached.
    unsafe { windows_sys::Win32::System::Console::AttachConsole(u32::MAX) };
}

/// The owner's own process: it makes the password and seals it with the owner's DPAPI key, so
/// the key is the owner's even when another admin approves UAC; only the admin step sets it.
pub fn setup() -> io::Result<()> {
    let password = new_password()?;
    as_admin("setup", Some(&password))?;
    account::seal_password(&password)
        .map_err(|e| io::Error::other(guard::late_failure(&e.to_string())))
}

/// The sealed password goes first: from then on nothing starts as the sandbox user. The checks
/// come before it, so a refused uninstall removes nothing.
fn uninstall() -> io::Result<()> {
    guard::in_order(
        || check_first("uninstall"),
        account::forget_password,
        || as_admin("uninstall", None),
    )
}

fn is_admin() -> bool {
    // SAFETY: plain query of this process's token.
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// What would refuse `step` before anything is changed.
fn check_first(step: &str) -> io::Result<()> {
    guard::refuse_foreign_shared()
        .map_err(|e| io::Error::other(guard::not_started(step, &e.to_string())))?;
    // A process that already has admin asks UAC for nothing.
    match (!is_admin()).then(|| guard::unsafe_program(step)).flatten() {
        Some(refusal) => Err(io::Error::other(refusal)),
        None => Ok(()),
    }
}

/// Who asked for the admin step, and where it reads the password from.
struct Caller<'a> {
    owner: &'a str,
    pipe: &'a str,
}

/// Runs `step` with admin: here when this process already has it (CI), otherwise in a copy of
/// this program started through UAC, which gets the password over a pipe only the owner may
/// open and writes what it did to a log this process prints.
fn as_admin(step: &str, password: Option<&str>) -> io::Result<()> {
    // Asked here too, so nobody is shown a UAC window for a step that would stop.
    check_first(step)?;
    let late = |cause: &str| io::Error::other(guard::late_failure(cause));
    let owner = super::token::user_sid_text()?;
    if is_admin() {
        guard::system_dlls_only()?;
        return run_step(step, &owner, password).map_err(|e| late(&e.to_string()));
    }
    let id = uuid::Uuid::now_v7();
    let pipe = format!(r"\\.\pipe\lite-code-setup-{id}");
    let log = std::env::temp_dir().join(format!("lite-code-sandbox-{id}.log"));
    say("กำลังขอสิทธิ์ผู้ดูแล (UAC)…");
    let args = format!(
        "sandbox admin {step} --for {owner} --pipe {pipe} --log \"{}\"",
        log.display()
    );
    let child =
        elevated::start(&args).map_err(|e| io::Error::other(guard::start_failure(&e, step)))?;
    elevated::send(&child, &pipe, password.unwrap_or_default())
        .map_err(|e| late(&e.to_string()))?;
    let code = elevated::wait(child);
    let done = std::fs::read_to_string(&log).unwrap_or_else(|_| NO_LOG.to_string());
    let _ = std::fs::remove_file(&log);
    say(&done);
    if code == 0 {
        Ok(())
    } else {
        Err(late(&done))
    }
}

/// `lite-code sandbox admin <step> …`: the copy UAC started.
fn admin_step(step: &str, caller: Caller, log: &Path) -> i32 {
    // First, before anything makes Windows load another DLL.
    if guard::system_dlls_only().is_err() {
        return 1;
    }
    let is_sid = caller.owner.starts_with("S-1-")
        && caller
            .owner
            .chars()
            .all(|c| c.is_ascii_digit() || c == '-' || c == 'S');
    let is_ours = caller.pipe.starts_with(r"\\.\pipe\lite-code-setup-");
    if !is_sid || !is_ours {
        return 2;
    }
    let result = elevated::receive(caller.pipe, caller.owner)
        .and_then(|password| run_step(step, caller.owner, Some(&password)));
    let text = match &result {
        Ok(()) => "เสร็จ".to_string(),
        Err(e) => format!("ไม่สำเร็จ: {e}"),
    };
    let _ = std::fs::write(log, text);
    i32::from(result.is_err())
}

fn run_step(step: &str, owner: &str, password: Option<&str>) -> io::Result<()> {
    match (step, password) {
        ("setup", Some(password)) if !password.is_empty() => set_up(owner, password),
        ("uninstall", _) => take_down(),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, USAGE)),
    }
}

fn set_up(owner: &str, password: &str) -> io::Result<()> {
    guard::refuse_foreign_shared()?;
    make_shared_folder(owner)?;
    create_user(password)?;
    let sid = account::sid_of(account::USER).ok_or_else(|| io::Error::other("no sandbox user"))?;
    deny_rights(&sid)?;
    hide_from_sign_in()?;
    let profile = create_profile(&sid)?;
    record_and_add(&profile, &account::profile_write_sid(), MODIFY, Reach::Tree)?;
    let exe = guard::program()?;
    record_and_add(&exe, &sid, READ_EXECUTE, Reach::Here)?;
    wfp::block(&sid)?;
    account::save(&Account {
        user: account::USER.into(),
        sid,
        profile,
    })
}

/// `%ProgramData%\LiteCode\sandbox`, not inheriting ProgramData's "users may create": admins
/// and SYSTEM in full, the owner may change files (project grants are recorded there without
/// admin), every other user (the sandbox user too) may only read.
fn make_shared_folder(owner: &str) -> io::Result<()> {
    let [parent, sandbox] = guard::shared_folders(owner);
    acl::create_folder(&parent.0, &parent.1)?;
    acl::create_folder(&sandbox.0, &sandbox.1)?;
    // Again: someone may have made one since the step began.
    guard::refuse_foreign_shared()?;
    acl::set_protected(&sandbox.0, &sandbox.1)
}

/// Each step is tried even when one before it failed; the first failure is reported. The account
/// record goes first and the filters last, so no run starts while any of it is half gone.
fn take_down() -> io::Result<()> {
    guard::refuse_foreign_shared()?;
    account::forget_account();
    let sid = account::sid_of(account::USER);
    let mut results = vec![disable_user()];
    project::ungrant_all();
    if let Some(sid) = &sid {
        results.push(remove_rights(sid));
        // SAFETY: the SID string is null-terminated; a missing profile only returns false.
        unsafe {
            windows_sys::Win32::UI::Shell::DeleteProfileW(
                ffi::wide(sid).as_ptr(),
                ptr::null(),
                ptr::null(),
            )
        };
    }
    results.push(delete_user());
    // SAFETY: the strings are null-terminated; a missing value only returns an error code.
    unsafe {
        RegDeleteKeyValueW(
            HKEY_LOCAL_MACHINE,
            ffi::wide(HIDDEN_USERS).as_ptr(),
            ffi::wide(account::USER).as_ptr(),
        )
    };
    let _ = std::fs::remove_dir_all(account::shared_folder());
    results.push(wfp::unblock());
    results.into_iter().collect()
}

fn disable_user() -> io::Result<()> {
    let info = USER_INFO_1008 {
        usri1008_flags: UF_SCRIPT | UF_ACCOUNTDISABLE,
    };
    let mut bad = 0;
    let name = ffi::wide(account::USER);
    // SAFETY: `info` and the name outlive the call.
    let status = unsafe {
        NetUserSetInfo(
            ptr::null(),
            name.as_ptr(),
            1008,
            (&info as *const USER_INFO_1008).cast(),
            &mut bad,
        )
    };
    match status {
        0 | NO_SUCH_USER => Ok(()),
        code => Err(io::Error::other(format!("NetUserSetInfo {code}"))),
    }
}

fn delete_user() -> io::Result<()> {
    // SAFETY: the name is null-terminated.
    match unsafe { NetUserDel(ptr::null(), ffi::wide(account::USER).as_ptr()) } {
        0 | NO_SUCH_USER => Ok(()),
        code => Err(io::Error::other(format!("NetUserDel {code}"))),
    }
}

/// 32 random bytes as hex, plus one of each class a password policy may ask for.
pub(super) fn new_password() -> io::Result<zeroize::Zeroizing<String>> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(zeroize::Zeroizing::new(format!("{hex}Aa1!")))
}

fn create_user(password: &str) -> io::Result<()> {
    let (name, password, comment) = (
        ffi::wide(account::USER),
        zeroize::Zeroizing::new(ffi::wide(password)),
        ffi::wide("Lite Code: runs agent commands without network or access to your files"),
    );
    let user = USER_INFO_1 {
        usri1_name: name.as_ptr() as *mut u16,
        usri1_password: password.as_ptr() as *mut u16,
        usri1_password_age: 0,
        usri1_priv: USER_PRIV_USER,
        usri1_home_dir: ptr::null_mut(),
        usri1_comment: comment.as_ptr() as *mut u16,
        usri1_flags: UF_SCRIPT | UF_DONT_EXPIRE_PASSWD | UF_PASSWD_CANT_CHANGE,
        usri1_script_path: ptr::null_mut(),
    };
    let mut bad = 0;
    // SAFETY: `user` and its strings outlive the call.
    let status = unsafe {
        NetUserAdd(
            ptr::null(),
            1,
            (&user as *const USER_INFO_1).cast(),
            &mut bad,
        )
    };
    match status {
        0 => Ok(()),
        USER_EXISTS => set_password(&name, &password),
        code => Err(io::Error::other(format!("NetUserAdd {code}"))),
    }
}

fn set_password(name: &[u16], password: &[u16]) -> io::Result<()> {
    let info = USER_INFO_1003 {
        usri1003_password: password.as_ptr() as *mut u16,
    };
    let mut bad = 0;
    // SAFETY: `info` and the strings outlive the call.
    let status = unsafe {
        NetUserSetInfo(
            ptr::null(),
            name.as_ptr(),
            1003,
            (&info as *const USER_INFO_1003).cast(),
            &mut bad,
        )
    };
    match status {
        0 => Ok(()),
        code => Err(io::Error::other(format!("NetUserSetInfo {code}"))),
    }
}

fn deny_rights(sid: &str) -> io::Result<()> {
    with_policy(sid, |policy, sid| {
        let names: Vec<Vec<u16>> = DENIED_RIGHTS.iter().map(|r| ffi::wide(r)).collect();
        let rights: Vec<LSA_UNICODE_STRING> = names
            .iter()
            .map(|n| LSA_UNICODE_STRING {
                Length: ((n.len() - 1) * 2) as u16,
                MaximumLength: (n.len() * 2) as u16,
                Buffer: n.as_ptr() as *mut u16,
            })
            .collect();
        // SAFETY: `rights` and its strings outlive the call.
        unsafe { LsaAddAccountRights(policy, sid, rights.as_ptr(), rights.len() as u32) }
    })
}

fn remove_rights(sid: &str) -> io::Result<()> {
    with_policy(sid, |policy, sid| {
        // SAFETY: `true` takes every right off; no list is read.
        unsafe { LsaRemoveAccountRights(policy, sid, true, ptr::null(), 0) }
    })
}

fn with_policy(
    sid: &str,
    work: impl FnOnce(LSA_HANDLE, windows_sys::Win32::Security::PSID) -> i32,
) -> io::Result<()> {
    let sid = super::token::OwnedSid::parse(sid)?;
    // SAFETY: all-zero LSA_OBJECT_ATTRIBUTES is what LsaOpenPolicy expects.
    let attributes: LSA_OBJECT_ATTRIBUTES = unsafe { std::mem::zeroed() };
    let mut policy = 0;
    let access = POLICY_CREATE_ACCOUNT | POLICY_LOOKUP_NAMES;
    // SAFETY: the policy handle is closed below.
    let status = unsafe {
        let opened = LsaOpenPolicy(ptr::null(), &attributes, access as u32, &mut policy);
        if opened != 0 {
            opened
        } else {
            let status = work(policy, sid.0);
            LsaClose(policy);
            status
        }
    };
    match status {
        0 => Ok(()),
        // SAFETY: plain conversion.
        status => Err(io::Error::from_raw_os_error(
            unsafe { LsaNtStatusToWinError(status) } as i32,
        )),
    }
}

fn hide_from_sign_in() -> io::Result<()> {
    let zero = 0u32;
    // SAFETY: the strings are null-terminated; the value is 4 bytes.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            ffi::wide(HIDDEN_USERS).as_ptr(),
            ffi::wide(account::USER).as_ptr(),
            REG_DWORD,
            (&zero as *const u32).cast(),
            4,
        )
    };
    win32(status)
}

fn create_profile(sid: &str) -> io::Result<PathBuf> {
    let mut path = [0u16; 260];
    // SAFETY: `path` is as long as the length passed.
    let hr = unsafe {
        windows_sys::Win32::UI::Shell::CreateProfile(
            ffi::wide(sid).as_ptr(),
            ffi::wide(account::USER).as_ptr(),
            path.as_mut_ptr(),
            path.len() as u32,
        )
    };
    if hr != 0 && hr != ALREADY_EXISTS {
        return Err(io::Error::other(format!("CreateProfile {hr:#x}")));
    }
    profile_path(sid).ok_or_else(|| io::Error::other("no profile folder for the sandbox user"))
}

fn profile_path(sid: &str) -> Option<PathBuf> {
    let mut buffer = [0u16; 520];
    let mut len = (buffer.len() * 2) as u32;
    // SAFETY: `buffer` is `len` bytes long.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            ffi::wide(&format!(r"{PROFILE_LIST}\{sid}")).as_ptr(),
            ffi::wide("ProfileImagePath").as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut len,
        )
    };
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(0);
    (status == 0 && end > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..end])))
}

fn record_and_add(path: &Path, sid: &str, rights: u32, reach: Reach) -> io::Result<()> {
    let change = Change {
        sids: vec![sid.to_string()],
        ..Change::at(path, reach)
    };
    super::journal::record_to(&project::granted_file(), &change)?;
    acl::add(path, &[(sid, GRANT_ACCESS, rights)], reach)
}

/// `lite-code sandbox grant <folder>`: the first grant of a large project, with its progress.
fn grant(folder: &Path) -> io::Result<()> {
    let account::Readiness::Ready(account) = account::readiness() else {
        return Err(io::Error::other(account::NOT_SET_UP));
    };
    let roots = crate::sandbox::WriteRoots::new(&[folder.to_path_buf()])?;
    project::ensure(&account, &roots.rules(), &mut |done| {
        say(&format!("ให้สิทธิ์แล้ว {done} รายการ…"))
    })
}

/// Any sign-in right still held by `sid` (the uninstall check).
#[cfg(test)]
pub(super) fn has_rights(sid: &str) -> bool {
    let mut count = 0;
    let listed = with_policy(sid, |policy, sid| {
        let mut rights = ptr::null_mut();
        // SAFETY: `rights` is freed with LsaFreeMemory when filled.
        let status = unsafe { LsaEnumerateAccountRights(policy, sid, &mut rights, &mut count) };
        if status == 0 {
            // SAFETY: allocated by the call above.
            unsafe { LsaFreeMemory(rights.cast()) };
        }
        status
    });
    listed.is_ok() && count > 0
}

#[cfg(test)]
pub(super) fn profile_left(sid: &str) -> bool {
    let users = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let folder = users.and_then(|home| home.parent().map(|p| p.join(account::USER)));
    profile_path(sid).is_some() || folder.is_some_and(|f| f.exists())
}

#[cfg(test)]
pub(super) fn hidden_value_left() -> bool {
    let mut value = 0u32;
    let mut len = 4u32;
    // SAFETY: `value` is `len` bytes long.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            ffi::wide(HIDDEN_USERS).as_ptr(),
            ffi::wide(account::USER).as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut len,
        )
    };
    status == 0
}

fn win32(status: u32) -> io::Result<()> {
    match status {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}
