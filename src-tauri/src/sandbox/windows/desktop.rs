//! A desktop of its own for sandboxed runs (review round 4 item 5): windows on the owner's desktop
//! are out of reach, so a command cannot find them, post them messages, hook their input or send
//! keys to them. The window station is shared (Windows has one per session), but the sandbox user
//! gets only what starting a program needs there, not the clipboard. Made once per Lite Code
//! process and kept open while it runs; Windows removes both when the session ends.
use super::ffi;
use std::sync::OnceLock;
use std::{io, ptr};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::Authorization::*;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::System::StationsAndDesktops::*;

/// WINSTA_ENUMDESKTOPS | WINSTA_READATTRIBUTES | WINSTA_ACCESSGLOBALATOMS | WINSTA_EXITWINDOWS |
/// READ_CONTROL: no clipboard, no screen reading, no new desktops. The last two are the least
/// Windows starts a program with (without them: 0xC0000142, measured 2026-12-24); the job's UI
/// limits still stop a sign-out.
const STATION_RIGHTS: u32 = 0x20063;
const GENERIC_ALL: u32 = 0x1000_0000;

/// `<window station>\<desktop>` for STARTUPINFO.lpDesktop.
pub fn for_sandbox(user_sid: &str) -> io::Result<String> {
    static MADE: OnceLock<Result<String, String>> = OnceLock::new();
    let made = MADE.get_or_init(|| make(user_sid).map_err(|e| e.to_string()));
    made.clone().map_err(io::Error::other)
}

fn make(user_sid: &str) -> io::Result<String> {
    // SAFETY: a pseudo handle owned by the system; not closed.
    let station = unsafe { GetProcessWindowStation() };
    if station.is_null() {
        return Err(io::Error::last_os_error());
    }
    let ace = format!("(A;;{STATION_RIGHTS:#x};;;{user_sid})");
    add_ace(station, &ace)?;
    let name = format!("LiteCodeSandbox-{}", std::process::id());
    let owner = super::token::user_sid_text()?;
    // RC: the command's write-restricted token passes only with a restricting SID granted too.
    let sddl = format!("D:P(A;;GA;;;{user_sid})(A;;GA;;;RC)(A;;GA;;;{owner})(A;;GA;;;SY)");
    let sd = Descriptor::parse(&sddl)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    // SAFETY: the name and descriptor outlive the call; the handle is kept for the process's life.
    let desktop = unsafe {
        CreateDesktopW(
            ffi::wide(&name).as_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            GENERIC_ALL,
            &attributes,
        )
    };
    if desktop.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(format!("{}\\{name}", station_name(station)?))
}

fn station_name(station: HWINSTA) -> io::Result<String> {
    let mut name = [0u16; 256];
    let mut needed = 0;
    // SAFETY: `name` is as long as the size passed.
    let ok = unsafe {
        GetUserObjectInformationW(
            station as HANDLE,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            (name.len() * 2) as u32,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let end = name.iter().position(|&c| c == 0).unwrap_or(0);
    Ok(String::from_utf16_lossy(&name[..end]))
}

fn dacl_text(object: HWINSTA) -> io::Result<String> {
    let mut sd = ptr::null_mut();
    // SAFETY: `sd` is freed with LocalFree by `Descriptor`.
    let status = unsafe {
        GetSecurityInfo(
            object as HANDLE,
            SE_WINDOW_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut sd,
        )
    };
    match status {
        0 => Descriptor(sd).to_text(),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

/// Adds `ace` to the object's DACL unless it is there already.
fn add_ace(object: HWINSTA, ace: &str) -> io::Result<()> {
    let text = dacl_text(object)?;
    // Windows writes rights its own way (`0x20063` as letters), so compare what it would write.
    let written = Descriptor::parse(&format!("D:{ace}"))?.to_text()?;
    if text.contains(written.trim_start_matches("D:")) {
        return Ok(());
    }
    let new = Descriptor::parse(&format!("{text}{ace}"))?;
    let (mut present, mut new_dacl, mut defaulted) = (0, ptr::null_mut(), 0);
    // SAFETY: `new` is a valid descriptor; the DACL points into it.
    unsafe { GetSecurityDescriptorDacl(new.0, &mut present, &mut new_dacl, &mut defaulted) };
    // SAFETY: as above.
    let status = unsafe {
        SetSecurityInfo(
            object as HANDLE,
            SE_WINDOW_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            new_dacl,
            ptr::null(),
        )
    };
    match status {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

/// A security descriptor the system allocated, freed on drop.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn parse(sddl: &str) -> io::Result<Self> {
        let mut sd = ptr::null_mut();
        // SAFETY: the text is null-terminated; the descriptor is freed on drop.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                ffi::wide(sddl).as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(sd))
    }

    fn to_text(&self) -> io::Result<String> {
        let mut text = ptr::null_mut();
        // SAFETY: the descriptor is valid; `text` is freed below.
        let ok = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                self.0,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a null-terminated string allocated by the call.
        let value = unsafe {
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(text, len))
        };
        // SAFETY: allocated by the call above.
        unsafe { ffi::LocalFree(text.cast()) };
        Ok(value)
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the system for this descriptor.
        unsafe { ffi::LocalFree(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window station outlives Lite Code, so an entry added again at every start would pile up.
    #[test]
    fn r6a_the_same_entry_is_added_to_a_window_object_only_once() {
        let sid = "S-1-5-21-1-2-3-4";
        let name = ffi::wide(&format!("LiteCodeAceTest-{}", std::process::id()));
        // SAFETY: the name is null-terminated; the desktop is closed below.
        let desktop = unsafe {
            CreateDesktopW(
                name.as_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                GENERIC_ALL,
                ptr::null(),
            )
        };
        assert!(!desktop.is_null());
        let ace = format!("(A;;{STATION_RIGHTS:#x};;;{sid})");

        add_ace(desktop, &ace).unwrap();
        add_ace(desktop, &ace).unwrap();

        let count = dacl_text(desktop).unwrap().matches(sid).count();
        // SAFETY: made above, closed once.
        unsafe { CloseDesktop(desktop) };
        assert_eq!(count, 1);
    }
}
