//! The token a sandboxed command runs with (D90, D129). The runner (`runner`) already runs as the
//! sandbox user, a separate local account that cannot read the owner's profile and has no network
//! (`wfp`); it then drops every privilege but traverse and makes its token write-restricted: a
//! write is allowed only where a write SID of this run's roots (`account`), the logon session,
//! RESTRICTED or Everyone is granted it as well. Folders open to signed-in users (`C:\_DATA` grants
//! Authenticated Users Modify) therefore stay read-only outside the roots, and so does another
//! project the sandbox user was granted. A folder that grants Everyone itself stays writable (D132).
use super::ffi::*;
use std::ffi::c_void;
use std::{io, mem, ptr};

/// What Windows grants restricted code on its own objects (the window station).
const RESTRICTED: &str = "S-1-5-12";
/// `NUL` lets only Everyone write, RESTRICTED just read; without it batch files, npm and git all
/// fail (measured 2026-12-24, D132).
const EVERYONE: &str = "S-1-1-0";
const SYSTEM: &str = "S-1-5-18";
/// Writes are checked against the restricting SIDs too; reads are not.
const WRITE_RESTRICTED: u32 = 0x8;
const GENERIC_ALL: u32 = 0x1000_0000;

/// An owned Win32 handle.
pub struct Token(pub Handle);

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle is open and closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

/// A SID the system allocated, freed on drop.
pub struct OwnedSid(pub Sid);

impl OwnedSid {
    pub fn parse(text: &str) -> io::Result<Self> {
        let mut sid = ptr::null_mut();
        // SAFETY: `text` is null-terminated; the SID is freed on drop.
        if unsafe { ConvertStringSidToSidW(wide(text).as_ptr(), &mut sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(sid))
    }
}

impl Drop for OwnedSid {
    fn drop(&mut self) {
        // SAFETY: allocated by ConvertStringSidToSidW.
        unsafe { LocalFree(self.0) };
    }
}

/// Whether this process's token is already restricted.
pub fn is_restricted() -> io::Result<bool> {
    let own = own_token()?;
    // SAFETY: the token handle is open.
    Ok(unsafe { windows_sys::Win32::Security::IsTokenRestricted(own.0) } != 0)
}

/// This process's token, write-restricted to `write_sids`, RESTRICTED, Everyone and the logon session
/// (the window station and its own objects), with every privilege but traverse dropped.
pub fn write_restricted(write_sids: &[String]) -> io::Result<Token> {
    let own = own_token()?;
    let groups = groups(&own)?;
    let logon = logon_sid(&groups).ok_or_else(|| io::Error::other("no logon SID"))?;
    let sids: Vec<OwnedSid> = [RESTRICTED, EVERYONE]
        .into_iter()
        .chain(write_sids.iter().map(String::as_str))
        .map(OwnedSid::parse)
        .collect::<io::Result<_>>()?;
    let restrict: Vec<SidAndAttributes> = std::iter::once(logon)
        .chain(sids.iter().map(|s| s.0))
        .map(|sid| SidAndAttributes { sid, attributes: 0 })
        .collect();
    let mut new = ptr::null_mut();
    // SAFETY: every SID pointer lives until the call returns; `new` is closed by `Token`.
    let made = unsafe {
        CreateRestrictedToken(
            own.0,
            DISABLE_MAX_PRIVILEGE | WRITE_RESTRICTED,
            0,
            ptr::null(),
            0,
            ptr::null(),
            restrict.len() as u32,
            restrict.as_ptr(),
            &mut new,
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = Token(new);
    set_default_dacl(&token, logon)?;
    Ok(token)
}

fn own_token() -> io::Result<Token> {
    let mut token = ptr::null_mut();
    // SAFETY: the pseudo handle of this process needs no closing.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Token(token))
}

/// TOKEN_GROUPS as raw bytes, aligned for the SID pointers inside.
fn groups(token: &Token) -> io::Result<Vec<u64>> {
    let mut len = 0;
    // SAFETY: a size query; the call fails and writes the size needed.
    unsafe { GetTokenInformation(token.0, TOKEN_GROUPS, ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds `len` bytes.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TOKEN_GROUPS,
            buf.as_mut_ptr().cast(),
            len,
            &mut len,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buf)
}

/// The logon session SID: the window station and desktop grant it, so a process without it
/// cannot start.
fn logon_sid(groups: &[u64]) -> Option<Sid> {
    let base = groups.as_ptr().cast::<u8>();
    // SAFETY: TOKEN_GROUPS is a u32 count followed by that many aligned SID_AND_ATTRIBUTES.
    unsafe {
        let count = *(base as *const u32);
        let first = base.add(mem::size_of::<usize>()) as *const SidAndAttributes;
        (0..count as usize)
            .map(|i| &*first.add(i))
            .find(|g| g.attributes & SE_GROUP_LOGON_ID == SE_GROUP_LOGON_ID)
            .map(|g| g.sid)
    }
}

/// Objects the process makes (its own threads, pipes) grant SYSTEM and the logon session, a
/// restricting SID, so the process can still open them.
fn set_default_dacl(token: &Token, logon: Sid) -> io::Result<()> {
    let system = OwnedSid::parse(SYSTEM)?;
    let entries = [system.0, logon].map(|sid| ExplicitAccess {
        permissions: GENERIC_ALL,
        mode: GRANT_ACCESS,
        inheritance: 0,
        trustee: Trustee {
            multiple: ptr::null_mut(),
            multiple_operation: 0,
            form: TRUSTEE_IS_SID,
            kind: 0,
            name: sid,
        },
    });
    let mut acl: *mut c_void = ptr::null_mut();
    // SAFETY: two entries, no old ACL; the new ACL is freed below.
    let status = unsafe { SetEntriesInAclW(2, entries.as_ptr(), ptr::null(), &mut acl) };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let info = DefaultDacl { dacl: acl };
    let len = mem::size_of::<DefaultDacl>() as u32;
    // SAFETY: `info` points at the ACL made above.
    let ok = unsafe {
        SetTokenInformation(
            token.0,
            TOKEN_DEFAULT_DACL,
            (&info as *const DefaultDacl).cast(),
            len,
        )
    };
    // SAFETY: allocated by SetEntriesInAclW.
    unsafe { LocalFree(acl) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The logon session SID of this process as text: an ACE for it gives Lite Code itself a right
/// (WRITE_OWNER, to take a label off) that nothing else on the machine holds.
pub fn logon_sid_text() -> io::Result<String> {
    let groups = groups(&own_token()?)?;
    let logon = logon_sid(&groups).ok_or_else(|| io::Error::other("no logon SID"))?;
    sid_text(logon)
}

/// The SID of the user this process runs as.
pub fn user_sid_text() -> io::Result<String> {
    let own = own_token()?;
    let mut len = 0;
    // SAFETY: a size query; the call fails and writes the size needed.
    unsafe { GetTokenInformation(own.0, TOKEN_USER, ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds `len` bytes; TOKEN_USER starts with the SID pointer.
    let ok =
        unsafe { GetTokenInformation(own.0, TOKEN_USER, buf.as_mut_ptr().cast(), len, &mut len) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    sid_text(buf[0] as Sid)
}

pub fn sid_text(sid: Sid) -> io::Result<String> {
    let mut text = ptr::null_mut();
    // SAFETY: `sid` is valid; `text` is freed by `take_local_string`.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above.
    Ok(unsafe { take_local_string(text) })
}

/// Swaps the primary token of a child created suspended, before its first instruction runs; allowed
/// without a privilege because the new token is cut down from the caller's own.
pub fn assign(process: Handle, token: &Token) -> io::Result<()> {
    let info = ProcessAccessToken {
        token: token.0,
        thread: ptr::null_mut(),
    };
    let len = mem::size_of::<ProcessAccessToken>() as u32;
    // SAFETY: the process handle is open and the child has not run yet.
    let status = unsafe {
        NtSetInformationProcess(
            process,
            PROCESS_ACCESS_TOKEN,
            (&info as *const ProcessAccessToken).cast(),
            len,
        )
    };
    if status < 0 {
        return Err(io::Error::other(format!(
            "NtSetInformationProcess {status:#x}"
        )));
    }
    Ok(())
}
