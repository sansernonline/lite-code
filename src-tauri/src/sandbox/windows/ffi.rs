//! The Win32 calls the backend needs, declared by hand like `proc::tree` (no `windows-sys`).
use std::ffi::c_void;

pub type Handle = *mut c_void;
pub type Sid = *mut c_void;

pub const TOKEN_ALL_ACCESS: u32 = 0xF01FF;
pub const DISABLE_MAX_PRIVILEGE: u32 = 0x1;
pub const TOKEN_USER: i32 = 1;
pub const TOKEN_GROUPS: i32 = 2;
pub const TOKEN_DEFAULT_DACL: i32 = 6;
pub const SE_GROUP_LOGON_ID: u32 = 0xC000_0000;
/// NtSetInformationProcess `ProcessAccessToken`: allowed on a suspended child before it runs.
pub const PROCESS_ACCESS_TOKEN: i32 = 9;

pub const SE_FILE_OBJECT: i32 = 1;
pub const OWNER_SECURITY_INFORMATION: u32 = 0x1;
pub const DACL_SECURITY_INFORMATION: u32 = 0x4;
pub const LABEL_SECURITY_INFORMATION: u32 = 0x10;
pub const SDDL_REVISION_1: u32 = 1;
pub const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;
pub const UNPROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x2000_0000;
pub const SE_DACL_PROTECTED: u16 = 0x1000;
pub const SE_DACL_AUTO_INHERITED: u16 = 0x0400;
pub const NO_INHERITANCE: u32 = 0;
pub const INHERITED_ACE: u8 = 0x10;
/// ACCESS_ALLOWED, ACCESS_DENIED and SYSTEM_MANDATORY_LABEL ACEs: the SID is at byte 8.
pub const SID_ACE_TYPES: [u8; 3] = [0, 1, 0x11];

pub const GRANT_ACCESS: u32 = 1;
pub const DENY_ACCESS: u32 = 3;
pub const SUB_CONTAINERS_AND_OBJECTS_INHERIT: u32 = 0x3;
pub const TRUSTEE_IS_SID: u32 = 0;

#[repr(C)]
pub struct SidAndAttributes {
    pub sid: Sid,
    pub attributes: u32,
}

#[repr(C)]
pub struct Trustee {
    pub multiple: *mut c_void,
    pub multiple_operation: u32,
    pub form: u32,
    pub kind: u32,
    pub name: Sid,
}

#[repr(C)]
pub struct ExplicitAccess {
    pub permissions: u32,
    pub mode: u32,
    pub inheritance: u32,
    pub trustee: Trustee,
}

#[repr(C)]
pub struct DefaultDacl {
    pub dacl: *mut c_void,
}

#[link(name = "advapi32")]
extern "system" {
    pub fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    pub fn CreateRestrictedToken(
        token: Handle,
        flags: u32,
        disable_count: u32,
        disable: *const SidAndAttributes,
        delete_count: u32,
        delete: *const c_void,
        restrict_count: u32,
        restrict: *const SidAndAttributes,
        new_token: *mut Handle,
    ) -> i32;
    pub fn GetTokenInformation(
        token: Handle,
        class: i32,
        info: *mut c_void,
        len: u32,
        returned: *mut u32,
    ) -> i32;
    pub fn SetTokenInformation(token: Handle, class: i32, info: *const c_void, len: u32) -> i32;
    pub fn ConvertStringSidToSidW(text: *const u16, sid: *mut Sid) -> i32;
    pub fn ConvertSidToStringSidW(sid: Sid, text: *mut *mut u16) -> i32;
    pub fn GetNamedSecurityInfoW(
        name: *const u16,
        object: i32,
        info: u32,
        owner: *mut Sid,
        group: *mut Sid,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        descriptor: *mut *mut c_void,
    ) -> u32;
    pub fn SetNamedSecurityInfoW(
        name: *const u16,
        object: i32,
        info: u32,
        owner: Sid,
        group: Sid,
        dacl: *const c_void,
        sacl: *const c_void,
    ) -> u32;
    pub fn SetEntriesInAclW(
        count: u32,
        entries: *const ExplicitAccess,
        old: *const c_void,
        new: *mut *mut c_void,
    ) -> u32;
    pub fn ConvertSecurityDescriptorToStringSecurityDescriptorW(
        descriptor: *const c_void,
        revision: u32,
        info: u32,
        text: *mut *mut u16,
        len: *mut u32,
    ) -> i32;
    pub fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        revision: u32,
        descriptor: *mut *mut c_void,
        len: *mut u32,
    ) -> i32;
    pub fn GetAce(acl: *const c_void, index: u32, ace: *mut *mut c_void) -> i32;
    pub fn DeleteAce(acl: *mut c_void, index: u32) -> i32;
    pub fn EqualSid(a: Sid, b: Sid) -> i32;
    pub fn GetSecurityDescriptorControl(
        descriptor: *const c_void,
        control: *mut u16,
        revision: *mut u32,
    ) -> i32;
    pub fn GetSecurityDescriptorDacl(
        descriptor: *const c_void,
        present: *mut i32,
        dacl: *mut *mut c_void,
        defaulted: *mut i32,
    ) -> i32;
    pub fn GetSecurityDescriptorSacl(
        descriptor: *const c_void,
        present: *mut i32,
        sacl: *mut *mut c_void,
        defaulted: *mut i32,
    ) -> i32;
    pub fn InitializeSecurityDescriptor(descriptor: *mut c_void, revision: u32) -> i32;
    pub fn SetSecurityDescriptorDacl(
        descriptor: *mut c_void,
        present: i32,
        dacl: *const c_void,
        defaulted: i32,
    ) -> i32;
    pub fn SetSecurityDescriptorControl(descriptor: *mut c_void, mask: u16, bits: u16) -> i32;
    pub fn SetFileSecurityW(name: *const u16, info: u32, descriptor: *const c_void) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetCurrentProcess() -> Handle;
    pub fn CloseHandle(handle: Handle) -> i32;
    pub fn LocalFree(memory: *mut c_void) -> *mut c_void;
    pub fn CreateDirectoryW(name: *const u16, attributes: *const c_void) -> i32;
    pub fn SetDefaultDllDirectories(flags: u32) -> i32;
    pub fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
    pub fn GetFileInformationByHandle(file: Handle, info: *mut FileInformation) -> i32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    pub fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
}

pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const STILL_ACTIVE: u32 = 259;
pub const ERROR_INVALID_PARAMETER: i32 = 87;

pub const JOB_BASIC_UI_RESTRICTIONS: i32 = 4;
pub const JOB_EXTENDED_LIMITS: i32 = 9;
pub const LIMIT_ACTIVE_PROCESS: u32 = 0x8;
pub const LIMIT_DIE_ON_UNHANDLED_EXCEPTION: u32 = 0x400;
pub const LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
/// Clipboard, desktops, global atoms, other processes' windows, system settings, log-off.
pub const UI_RESTRICT_ALL: u32 = 0xFF;

/// JOBOBJECT_EXTENDED_LIMIT_INFORMATION.
#[repr(C)]
#[derive(Default)]
pub struct ExtendedLimits {
    pub user_time_limits: [i64; 2],
    pub limit_flags: u32,
    pub working_set: [usize; 2],
    pub active_process_limit: u32,
    pub affinity: usize,
    pub priority_and_scheduling: [u32; 2],
    pub io_counters: [u64; 6],
    pub memory: [usize; 4],
}

/// BY_HANDLE_FILE_INFORMATION.
#[repr(C)]
#[derive(Default)]
pub struct FileInformation {
    pub attributes: u32,
    pub times: [u32; 6],
    pub volume_serial: u32,
    pub size: [u32; 2],
    pub links: u32,
    pub index: [u32; 2],
}

#[link(name = "ntdll")]
extern "system" {
    pub fn NtSetInformationProcess(
        process: Handle,
        class: i32,
        info: *const c_void,
        len: u32,
    ) -> i32;
}

/// PROCESS_ACCESS_TOKEN.
#[repr(C)]
pub struct ProcessAccessToken {
    pub token: Handle,
    pub thread: Handle,
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A Win32 string the system allocated, read and freed.
///
/// # Safety
/// `text` is a null-terminated string from a call that says to free it with `LocalFree`.
pub unsafe fn take_local_string(text: *mut u16) -> String {
    let mut len = 0;
    while *text.add(len) != 0 {
        len += 1;
    }
    let out = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
    LocalFree(text.cast());
    out
}
