//! Native "save as" and "open" boxes. The path comes from a person, never from the web view.
use std::path::PathBuf;

/// Longest path the box may hand back, in UTF-16 units.
const PATH_UNITS: usize = 4096;
/// `FNERR_BUFFERTOOSMALL`: the chosen path does not fit.
const TOO_SMALL: u32 = 0x3003;

/// `Ok(None)` when the user closes the box; `owner` is the window it belongs to.
pub fn save_archive_as(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    pick(true, owner)
}

pub fn open_archive(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    pick(false, owner)
}

/// The folder box of the grants (FR-FS-01); `Ok(None)` when the user closes it.
#[cfg(windows)]
pub fn pick_folder(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    // A thread of its own, for the same reason as `pick`.
    let box_thread = std::thread::spawn(move || show_folders(owner));
    box_thread.join().map_err(|_| "dialog_failed")?
}

#[cfg(not(windows))]
pub fn pick_folder(_owner: isize) -> Result<Option<PathBuf>, &'static str> {
    Ok(None)
}

#[cfg(windows)]
fn show_folders(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListEx, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS,
        BROWSEINFOW,
    };
    let title: Vec<u16> = "เลือกโฟลเดอร์ที่จะให้ Lite Code เข้าถึง\0"
        .encode_utf16()
        .collect();
    let mut path = vec![0u16; PATH_UNITS];
    // SAFETY: `title` is NUL-terminated and lives until the call returns, `path` is given with its
    // size, a zeroed BROWSEINFOW is the documented empty value and the item list is freed once.
    let is_read = unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut request: BROWSEINFOW = std::mem::zeroed();
        request.hwndOwner = owner as _;
        request.lpszTitle = title.as_ptr();
        request.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        let chosen = SHBrowseForFolderW(&request);
        let is_read = (!chosen.is_null())
            .then(|| SHGetPathFromIDListEx(chosen, path.as_mut_ptr(), PATH_UNITS as u32, 0) != 0);
        CoTaskMemFree(chosen as _);
        CoUninitialize();
        is_read
    };
    match is_read {
        None => Ok(None),
        Some(false) => Err("dialog_failed"),
        Some(true) => outcome(1, 0, &path),
    }
}

/// What the box left behind: a zero `chosen` with no error is the user closing it.
fn outcome(chosen: i32, error: u32, path: &[u16]) -> Result<Option<PathBuf>, &'static str> {
    if chosen == 0 {
        return match error {
            0 => Ok(None),
            TOO_SMALL => Err("path_too_long"),
            _ => Err("dialog_failed"),
        };
    }
    let length = path.iter().position(|&c| c == 0).ok_or("path_too_long")?;
    Ok(Some(from_units(&path[..length])))
}

#[cfg(windows)]
fn from_units(units: &[u16]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    std::ffi::OsString::from_wide(units).into()
}

#[cfg(not(windows))]
fn from_units(units: &[u16]) -> PathBuf {
    String::from_utf16_lossy(units).into()
}

#[cfg(windows)]
fn pick(is_save: bool, owner: isize) -> Result<Option<PathBuf>, &'static str> {
    // A thread of its own: the box wants a single-threaded COM apartment, which workers are not.
    let box_thread = std::thread::spawn(move || show(is_save, owner));
    box_thread.join().map_err(|_| "dialog_failed")?
}

#[cfg(windows)]
fn show(is_save: bool, owner: isize) -> Result<Option<PathBuf>, &'static str> {
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
        OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let filter = wide("Lite Code archive (*.jsonl)\0*.jsonl\0\0");
    let extension = wide("jsonl\0");
    let mut path = vec![0u16; PATH_UNITS];
    if is_save {
        let name = wide("lite-code-export.jsonl");
        path[..name.len()].copy_from_slice(&name);
    }
    // SAFETY: every pointer set below lives until the call returns, `path` is NUL-terminated and
    // its size is given; a zeroed OPENFILENAMEW is the documented empty value.
    let (chosen, error) = unsafe {
        let mut request: OPENFILENAMEW = std::mem::zeroed();
        request.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        request.hwndOwner = owner as _;
        request.lpstrFilter = filter.as_ptr();
        request.lpstrDefExt = extension.as_ptr();
        request.lpstrFile = path.as_mut_ptr();
        request.nMaxFile = PATH_UNITS as u32;
        let shared = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let chosen = if is_save {
            request.Flags = shared | OFN_OVERWRITEPROMPT;
            GetSaveFileNameW(&mut request)
        } else {
            request.Flags = shared | OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut request)
        };
        let error = CommDlgExtendedError();
        CoUninitialize();
        (chosen, error)
    };
    outcome(chosen, error, &path)
}

#[cfg(not(windows))]
fn pick(_is_save: bool, _owner: isize) -> Result<Option<PathBuf>, &'static str> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr_data_02_a_path_that_does_not_fit_is_an_error_not_a_cancel() {
        let path = [u16::from(b'a'), 0];

        assert_eq!(outcome(0, 0, &path), Ok(None));
        assert_eq!(outcome(0, TOO_SMALL, &path), Err("path_too_long"));
        assert_eq!(outcome(0, 1, &path), Err("dialog_failed"));
        assert_eq!(outcome(1, 0, &[1, 2]), Err("path_too_long"));
        assert_eq!(outcome(1, 0, &path), Ok(Some(PathBuf::from("a"))));
    }
}
