//! The sandbox account one-time setup made (D129). Its name, SID and profile folder sit in
//! ProgramData, which only admins write and the owner and the sandbox user read (`shared_folder`);
//! its password is sealed with the owner's DPAPI key in the owner's own app data, so only the
//! owner's Windows sign-in can read it back. The password never reaches a log.
//!
//! Each project folder has its own write SID, derived from its path: a run's token carries only
//! the SIDs of that run's roots, so it cannot write another project the sandbox user was granted.
use super::ffi;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::{io, ptr};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
};
use zeroize::Zeroizing;

pub const USER: &str = "LiteCodeSandbox";
/// Write SIDs are derived from these names, so they are the same on every machine.
const PROFILE_WRITE_NAME: &str = "liteCodeSandboxProfile";
const ROOT_WRITE_PREFIX: &str = "liteCodeSandboxWrite:";
const UI_FORBIDDEN: u32 = 0x1;
pub const NOT_SET_UP: &str = "ยังไม่ได้ตั้งค่ากล่องจำกัดสิทธิ์ของ Windows บนเครื่องนี้";
pub const SET_UP_REMEDY: &str = "รันคำสั่ง `lite-code sandbox setup` ครั้งเดียว แล้วกดอนุญาตในหน้าต่าง UAC ที่ขึ้นมา (สร้างผู้ใช้ออฟไลน์สำหรับรันคำสั่ง)";
pub const FILTERS_GONE: &str =
    "ตัวกันเน็ต (WFP filter) ของผู้ใช้กล่องจำกัดสิทธิ์หายไป คำสั่งจึงอาจต่อเน็ตได้ กล่องจึงไม่รันคำสั่ง";
pub const LOGON_OFF: &str =
    "บริการ Secondary Logon (seclogon) ของ Windows ถูกปิดอยู่ กล่องจำกัดสิทธิ์จึงเริ่มคำสั่งไม่ได้";
pub const LOGON_REMEDY: &str = "เปิด services.msc แล้วตั้ง Secondary Logon เป็น Manual หรือรัน `sc config seclogon start= demand` ในหน้าต่างผู้ดูแล";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub user: String,
    pub sid: String,
    pub profile: PathBuf,
}

pub enum Readiness {
    Ready(Account),
    NotSetUp,
    FiltersGone,
    SecondaryLogonOff,
}

/// `%LOCALAPPDATA%\com.litecode.app\sandbox` of the owner: the sealed password.
pub fn folder() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("com.litecode.app").join("sandbox")
}

/// `%ProgramData%\LiteCode\sandbox`: the account and the record of project grants.
pub fn shared_folder() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
    base.join("LiteCode").join("sandbox")
}

pub fn load() -> Option<Account> {
    let bytes = std::fs::read(shared_folder().join("account.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn readiness() -> Readiness {
    let Some(account) = load() else {
        return Readiness::NotSetUp;
    };
    if !folder().join("secret.bin").exists() || sid_of(&account.user).as_ref() != Some(&account.sid)
    {
        return Readiness::NotSetUp;
    }
    if !super::wfp::all_present() {
        return Readiness::FiltersGone;
    }
    if secondary_logon_disabled() {
        return Readiness::SecondaryLogonOff;
    }
    Readiness::Ready(account)
}

/// Written by the elevated setup step.
pub fn save(account: &Account) -> io::Result<()> {
    std::fs::write(
        shared_folder().join("account.json"),
        serde_json::to_vec_pretty(account)?,
    )
}

/// Sealed by the owner's own (not elevated) process, so the key is the owner's even when another
/// admin approved UAC.
pub fn seal_password(password: &str) -> io::Result<()> {
    std::fs::create_dir_all(folder())?;
    std::fs::write(
        folder().join("secret.bin"),
        dpapi(password.as_bytes(), Way::Seal)?,
    )
}

pub fn password() -> io::Result<Zeroizing<String>> {
    let sealed = std::fs::read(folder().join("secret.bin"))?;
    let plain = Zeroizing::new(dpapi(&sealed, Way::Open)?);
    String::from_utf8(plain.to_vec())
        .map(Zeroizing::new)
        .map_err(|_| io::Error::other("sandbox secret is not text"))
}

/// The owner's sealed password.
pub fn forget_password() {
    let _ = std::fs::remove_file(folder().join("secret.bin"));
}

/// The account record: without it nothing starts as the sandbox user.
pub fn forget_account() {
    let _ = std::fs::remove_file(shared_folder().join("account.json"));
}

enum Way {
    Seal,
    Open,
}

fn dpapi(data: &[u8], way: Way) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let none = ptr::null::<CRYPT_INTEGER_BLOB>();
    // SAFETY: `input` points at `data` for the call; `out` is freed below with LocalFree.
    let ok = unsafe {
        match way {
            Way::Seal => CryptProtectData(
                &input,
                ptr::null(),
                none,
                ptr::null(),
                ptr::null(),
                UI_FORBIDDEN,
                &mut out,
            ),
            Way::Open => CryptUnprotectData(
                &input,
                ptr::null_mut(),
                none,
                ptr::null(),
                ptr::null(),
                UI_FORBIDDEN,
                &mut out,
            ),
        }
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `out` holds `cbData` bytes allocated by the call.
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    // SAFETY: allocated by the call above.
    unsafe { ffi::LocalFree(out.pbData.cast()) };
    Ok(bytes)
}

/// The SID of a local account, or `None` when there is no such account.
pub fn sid_of(user: &str) -> Option<String> {
    use windows_sys::Win32::Security::LookupAccountNameW;
    let (mut sid, mut domain) = ([0u8; 128], [0u16; 256]);
    let (mut sid_len, mut domain_len, mut kind) = (128u32, 256u32, 0);
    // SAFETY: both buffers are as long as the lengths passed.
    let ok = unsafe {
        LookupAccountNameW(
            ptr::null(),
            ffi::wide(user).as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut sid_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut kind,
        )
    };
    (ok != 0)
        .then(|| super::token::sid_text(sid.as_mut_ptr().cast()).ok())
        .flatten()
}

/// The write SID of the sandbox user's own profile (its TEMP and APPDATA).
pub fn profile_write_sid() -> String {
    derived_sid(PROFILE_WRITE_NAME)
}

/// The write SID of one project folder (canonical path), from a hash of its path.
pub fn root_write_sid(root: &std::path::Path) -> String {
    let path = root.to_string_lossy().to_lowercase();
    derived_sid(&format!("{ROOT_WRITE_PREFIX}{path}"))
}

/// A SID made from a SHA-256 hash of `name`, all 256 bits of it, so nobody holds it but a token
/// restricted to it. Not a capability SID (`S-1-15-3-…`): Windows refuses those as restricting
/// SIDs (error 87, measured 2026-12-24). An account's SID has four numbers after `21`, this eight.
fn derived_sid(name: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(name.as_bytes());
    hash.chunks_exact(4).fold("S-1-5-21".to_string(), |sid, b| {
        format!("{sid}-{}", u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    })
}

/// Secondary Logon starts on demand; only a disabled service stops `CreateProcessWithLogonW`.
fn secondary_logon_disabled() -> bool {
    use windows_sys::Win32::System::Services::*;
    // SAFETY: plain calls; every handle opened is closed below.
    unsafe {
        let manager = OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return false;
        }
        let service = OpenServiceW(
            manager,
            ffi::wide("seclogon").as_ptr(),
            SERVICE_QUERY_CONFIG,
        );
        let mut buffer = [0u64; 1024];
        let mut needed = 0;
        let disabled = !service.is_null()
            && QueryServiceConfigW(service, buffer.as_mut_ptr().cast(), 8192, &mut needed) != 0
            && (*(buffer.as_ptr() as *const QUERY_SERVICE_CONFIGW)).dwStartType == SERVICE_DISABLED;
        if !service.is_null() {
            CloseServiceHandle(service);
        }
        CloseServiceHandle(manager);
        disabled
    }
}
