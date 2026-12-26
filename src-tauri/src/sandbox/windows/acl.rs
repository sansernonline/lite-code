//! ACL entries and mandatory labels on files and folders. `session` decides what goes where and
//! takes every change off again when the run ends. Each change reads the whole list, edits it and
//! writes it back, so all of them take one lock: two runs at once would lose each other's entry.
use super::ffi::*;
use super::token::OwnedSid;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::{io, ptr};

/// Read, write, run and delete itself, but not FILE_DELETE_CHILD: a read-only folder inside the
/// root can then be neither deleted nor renamed away by its parent's rights.
pub const MODIFY: u32 = 0x0013_01BF;
/// Every right that changes a file or folder, its name, its ACL or its owner.
pub const WRITE_RIGHTS: u32 = 0x000D_0156;
pub const READ_EXECUTE: u32 = 0x0012_00A9;
/// Setting a mandatory label needs it; the owner of a folder under `C:\` holds only WRITE_DAC.
pub const WRITE_OWNER: u32 = 0x0008_0000;
/// DELETE + FILE_DELETE_CHILD: the folder cannot be renamed away and made again.
pub const RENAME_RIGHTS: u32 = 0x0001_0040;
pub const FULL_CONTROL: u32 = 0x001F_01FF;
/// FILE_ADD_FILE + FILE_ADD_SUBDIRECTORY.
pub const ADD_CHILD: u32 = 0x6;
/// The Low label rounds 2–4 set on a root for each run.
#[cfg(test)]
pub const LOW_LABEL: &str = "S:(ML;OICI;NW;;;LW)";
/// ACE inheritance flags.
pub const FILES: u32 = 0x1;
pub const FOLDERS: u32 = 0x2;
pub const BELOW_ONLY: u32 = 0x8;

static LOCK: Mutex<()> = Mutex::new(());

/// How far a change reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    /// The path and everything below it: Windows re-applies inheritance down the whole tree.
    Tree,
    /// The path alone, written without walking below it.
    Here,
}

/// Adds `(sid, GRANT_ACCESS or DENY_ACCESS, rights)` entries in one write.
pub fn add(path: &Path, entries: &[(&str, u32, u32)], reach: Reach) -> io::Result<()> {
    let flags = match reach {
        Reach::Tree => SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Reach::Here => NO_INHERITANCE,
    };
    let entries: Vec<Entry> = entries.iter().map(|&(s, m, r)| (s, m, r, flags)).collect();
    change(path, &entries, None, reach)
}

/// `(sid, mode, rights, inheritance flags)`.
pub type Entry<'a> = (&'a str, u32, u32, u32);

/// Adds entries with their own inheritance flags, re-inherited down the whole tree.
pub fn add_inherited(path: &Path, entries: &[Entry]) -> io::Result<()> {
    change(path, entries, None, Reach::Tree)
}

/// `add_inherited` that calls `progress` with each file or folder done: a first grant on a large
/// project takes a while.
pub fn add_with_progress(
    path: &Path,
    entries: &[Entry],
    progress: &mut dyn FnMut(u64),
) -> io::Result<()> {
    let _one = lock();
    let old = Descriptor::read(path, DACL_SECURITY_INFORMATION)?;
    let new = merged(&old, entries)?;
    let name = wide(&path.to_string_lossy());
    let mut state = Progress {
        done: 0,
        report: progress,
    };
    // SAFETY: `new` is a valid ACL; `state` outlives the call that hands it to `on_object`.
    let status = unsafe {
        windows_sys::Win32::Security::Authorization::TreeSetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            new.0.cast(),
            ptr::null(),
            TREE_SEC_INFO_RESET_KEEP_EXPLICIT,
            Some(on_object),
            PROGRESS_EVERY_OBJECT,
            (&mut state as *mut Progress).cast(),
        )
    };
    check(status)
}

const TREE_SEC_INFO_RESET_KEEP_EXPLICIT: u32 = 3;
const PROGRESS_EVERY_OBJECT: i32 = 1;

struct Progress<'a> {
    done: u64,
    report: &'a mut dyn FnMut(u64),
}

unsafe extern "system" fn on_object(
    _name: windows_sys::core::PCWSTR,
    _status: u32,
    _invoke: *mut i32,
    args: *const c_void,
    _set: windows_sys::core::BOOL,
) {
    // SAFETY: `args` is the `Progress` passed in `add_with_progress`, alive for the whole call.
    let state = unsafe { &mut *(args as *mut Progress) };
    state.done += 1;
    if state.done % 1000 == 0 {
        (state.report)(state.done);
    }
}

/// Takes every entry these SIDs hold on `path` itself off, allow and deny alike (REVOKE_ACCESS
/// would leave the deny entries), and puts `label` back (`S:`: none) in the same write. When the
/// label cannot be written (no WRITE_OWNER), the entries still come off.
pub fn undo(path: &Path, sids: &[&str], label: Option<&str>, reach: Reach) -> io::Result<()> {
    let _one = lock();
    let result = strip(path, sids, label, reach);
    match result {
        Err(_) if label.is_some() => strip(path, sids, None, reach),
        _ => result,
    }
}

pub fn revoke(path: &Path, sids: &[&str]) -> io::Result<()> {
    undo(path, sids, None, Reach::Tree)
}

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn change(path: &Path, entries: &[Entry], label: Option<&str>, reach: Reach) -> io::Result<()> {
    let label = label.map(Label::parse).transpose()?;
    let _one = lock();
    let old = Descriptor::read(path, DACL_SECURITY_INFORMATION)?;
    let new = merged(&old, entries)?;
    write(path, &old, new.0, label.as_ref().map(|l| l.sacl), reach)
}

/// The DACL of `old` with `entries` added, in canonical order.
fn merged(old: &Descriptor, entries: &[Entry]) -> io::Result<Local> {
    let sids: Vec<OwnedSid> = entries
        .iter()
        .map(|(sid, ..)| OwnedSid::parse(sid))
        .collect::<io::Result<_>>()?;
    let explicit: Vec<ExplicitAccess> = entries
        .iter()
        .zip(&sids)
        .map(|((_, mode, rights, flags), sid)| access(sid, *mode, *rights, *flags))
        .collect();
    let mut new = ptr::null_mut();
    let count = explicit.len() as u32;
    // SAFETY: `old.dacl` lives in `old`; SetEntriesInAclW keeps the canonical order.
    check(unsafe { SetEntriesInAclW(count, explicit.as_ptr(), old.dacl, &mut new) })?;
    Ok(Local(new))
}

#[cfg(test)]
pub fn set_label(path: &Path, label: &str) -> io::Result<()> {
    change(path, &[], Some(label), Reach::Tree)
}

/// Takes the label set on `path` itself off (a Low label an older version left, round 4).
pub fn remove_label(path: &Path) -> io::Result<()> {
    undo(path, &[], Some("S:"), Reach::Tree)
}

/// Deletes the entries set on `path` itself whose SID is in `sids`, then writes the list back.
fn strip(path: &Path, sids: &[&str], label: Option<&str>, reach: Reach) -> io::Result<()> {
    let sids: Vec<OwnedSid> = sids
        .iter()
        .map(|s| OwnedSid::parse(s))
        .collect::<io::Result<_>>()?;
    // SAFETY: `sid` points into a live ACE; every parsed SID is valid.
    let hit = |sid: Sid| sids.iter().any(|s| unsafe { EqualSid(s.0, sid) } != 0);
    let info = DACL_SECURITY_INFORMATION | label.map_or(0, |_| LABEL_SECURITY_INFORMATION);
    let old = Descriptor::read(path, info)?;
    // SAFETY: both lists live in `old` until it drops.
    let changed = unsafe { delete_hits(old.dacl, &hit) }?;
    let new_label = match label {
        Some("S:") => unsafe { delete_hits(old.sacl, &|_| true) }?.then_some(None),
        Some(text) => Some(Some(Label::parse(text)?)),
        None => None,
    };
    if !changed && new_label.is_none() {
        return Ok(());
    }
    let sacl = new_label.map(|l| l.as_ref().map_or(old.sacl, |l| l.sacl));
    write(path, &old, old.dacl, sacl, reach)
}

/// # Safety
/// `list` is null or a valid ACL the caller may change.
unsafe fn delete_hits(list: *mut c_void, hit: &impl Fn(Sid) -> bool) -> io::Result<bool> {
    if list.is_null() {
        return Ok(false);
    }
    let count = *(list as *const u16).add(2);
    let mut deleted = false;
    for index in (0..u32::from(count)).rev() {
        let mut ace = ptr::null_mut();
        if GetAce(list, index, &mut ace) == 0 {
            return Err(io::Error::last_os_error());
        }
        let (kind, flags) = (*(ace as *const u8), *(ace as *const u8).add(1));
        let own = flags & INHERITED_ACE == 0 && SID_ACE_TYPES.contains(&kind);
        if own && hit((ace as *mut u8).add(8).cast()) {
            if DeleteAce(list, index) == 0 {
                return Err(io::Error::last_os_error());
            }
            deleted = true;
        }
    }
    Ok(deleted)
}

/// `Tree` lets Windows re-inherit down the tree (about 0.3 ms a file); `Here` writes the one
/// descriptor, keeping its inheritance flags.
fn write(
    path: &Path,
    old: &Descriptor,
    dacl: *mut c_void,
    sacl: Option<*mut c_void>,
    reach: Reach,
) -> io::Result<()> {
    let name = wide(&path.to_string_lossy());
    let control = old.control();
    if reach == Reach::Here {
        return write_here(&name, dacl, control);
    }
    let protection = if control & SE_DACL_PROTECTED != 0 {
        PROTECTED_DACL_SECURITY_INFORMATION
    } else {
        UNPROTECTED_DACL_SECURITY_INFORMATION
    };
    let label = sacl.map_or(0, |_| LABEL_SECURITY_INFORMATION);
    // SAFETY: both lists are valid for the call; protection is kept as it was.
    check(unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | protection | label,
            ptr::null_mut(),
            ptr::null_mut(),
            dacl,
            sacl.unwrap_or(ptr::null_mut()),
        )
    })
}

fn write_here(name: &[u16], dacl: *mut c_void, control: u16) -> io::Result<()> {
    let kept = SE_DACL_PROTECTED | SE_DACL_AUTO_INHERITED;
    // An absolute descriptor: 40 bytes on 64-bit Windows, pointer aligned.
    let mut buffer = [0u64; 5];
    let descriptor = buffer.as_mut_ptr().cast();
    // SAFETY: `descriptor` is big enough and outlives the calls; `dacl` is valid.
    let ok = unsafe {
        InitializeSecurityDescriptor(descriptor, SDDL_REVISION_1) != 0
            && SetSecurityDescriptorDacl(descriptor, 1, dacl, 0) != 0
            && SetSecurityDescriptorControl(descriptor, kept, control & kept) != 0
            && SetFileSecurityW(name.as_ptr(), DACL_SECURITY_INFORMATION, descriptor) != 0
    };
    if !ok {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn access(sid: &OwnedSid, mode: u32, rights: u32, inheritance: u32) -> ExplicitAccess {
    ExplicitAccess {
        permissions: rights,
        mode,
        inheritance,
        trustee: Trustee {
            multiple: ptr::null_mut(),
            multiple_operation: 0,
            form: TRUSTEE_IS_SID,
            kind: 0,
            name: sid.0,
        },
    }
}

/// A descriptor read from a file, freed on drop.
struct Descriptor {
    raw: *mut c_void,
    dacl: *mut c_void,
    sacl: *mut c_void,
}

impl Descriptor {
    fn read(path: &Path, info: u32) -> io::Result<Self> {
        let name = wide(&path.to_string_lossy());
        let mut read = Self {
            raw: ptr::null_mut(),
            dacl: ptr::null_mut(),
            sacl: ptr::null_mut(),
        };
        // SAFETY: `name` is null-terminated; the descriptor is freed on drop.
        check(unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                info,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut read.dacl,
                &mut read.sacl,
                &mut read.raw,
            )
        })?;
        Ok(read)
    }

    fn control(&self) -> u16 {
        let (mut control, mut revision) = (0u16, 0u32);
        // SAFETY: `raw` is valid while `self` lives.
        unsafe { GetSecurityDescriptorControl(self.raw, &mut control, &mut revision) };
        control
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by GetNamedSecurityInfoW.
        unsafe { LocalFree(self.raw) };
    }
}

/// Memory Windows allocated with LocalAlloc.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: allocated by the call that filled it.
        unsafe { LocalFree(self.0) };
    }
}

/// Replaces the DACL of `path` with a protected one from SDDL (`D:P…`), re-inherited below.
pub fn set_protected(path: &Path, sddl: &str) -> io::Result<()> {
    let mut descriptor = ptr::null_mut();
    // SAFETY: the text is null-terminated; the descriptor is freed by `Local`.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide(sddl).as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    let descriptor = Local(descriptor);
    let (mut present, mut defaulted, mut dacl) = (0, 0, ptr::null_mut());
    // SAFETY: the descriptor is the one just made.
    unsafe { GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut dacl, &mut defaulted) };
    let name = wide(&path.to_string_lossy());
    // SAFETY: `dacl` points into `descriptor`, alive for the call.
    check(unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            dacl,
            ptr::null_mut(),
        )
    })
}

/// Makes `path` with the owner (and DACL, when given) of the SDDL; one already there is left.
pub fn create_folder(path: &Path, sddl: &str) -> io::Result<()> {
    let mut descriptor = ptr::null_mut();
    // SAFETY: the text is null-terminated; the descriptor is freed by `Local`.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide(sddl).as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    let descriptor = Local(descriptor);
    let attributes = windows_sys::Win32::Security::SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<windows_sys::Win32::Security::SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let name = wide(&path.to_string_lossy());
    // SAFETY: the name and the attributes outlive the call.
    if unsafe { CreateDirectoryW(name.as_ptr(), (&raw const attributes).cast()) } != 0 {
        return Ok(());
    }
    match io::Error::last_os_error() {
        e if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        e => Err(e),
    }
}

/// A label list made from SDDL.
struct Label {
    _descriptor: Local,
    sacl: *mut c_void,
}

impl Label {
    fn parse(sddl: &str) -> io::Result<Self> {
        let mut descriptor = ptr::null_mut();
        // SAFETY: the text is null-terminated; the descriptor is freed by `Local`.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(sddl).as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        let descriptor = Local(descriptor);
        let (mut present, mut defaulted, mut sacl) = (0, 0, ptr::null_mut());
        // SAFETY: the descriptor is the one just made.
        unsafe { GetSecurityDescriptorSacl(descriptor.0, &mut present, &mut sacl, &mut defaulted) };
        Ok(Self {
            _descriptor: descriptor,
            sacl,
        })
    }
}

/// The label set on `path` itself (`S:` for none), to put back after the run.
pub fn own_label(path: &Path) -> io::Result<String> {
    let text = sddl(path, LABEL_SECURITY_INFORMATION)?;
    let own = text
        .split('(')
        .skip(1)
        .map(|e| e.trim_end_matches(')'))
        .filter(|e| !e.split(';').nth(1).unwrap_or("").contains("ID"));
    Ok(own.fold("S:".to_string(), |all, e| format!("{all}({e})")))
}

/// The security information `info` of `path` as SDDL.
pub fn sddl(path: &Path, info: u32) -> io::Result<String> {
    let read = Descriptor::read(path, info)?;
    let mut text = ptr::null_mut();
    // SAFETY: `read.raw` is valid; `text` is freed by `take_local_string`.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            read.raw,
            SDDL_REVISION_1,
            info,
            &mut text,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above.
    Ok(unsafe { take_local_string(text) })
}

fn check(status: u32) -> io::Result<()> {
    match status {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}
