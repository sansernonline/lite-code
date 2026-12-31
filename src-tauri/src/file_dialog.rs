//! Native "save as" and "open" boxes. The path comes from a person, never from the web view.
use std::path::PathBuf;

/// Longest path the box may hand back, in UTF-16 units.
const PATH_UNITS: usize = 4096;
/// `FNERR_BUFFERTOOSMALL`: the chosen path does not fit.
const TOO_SMALL: u32 = 0x3003;

/// `Ok(None)` when the user closes the box; `owner` is the window it belongs to.
pub fn save_archive_as(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    pick(Kind::SaveArchive, owner)
}

pub fn open_archive(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    pick(Kind::OpenArchive, owner)
}

/// A text file of memory to bring in (FR-MEM-04).
pub fn open_text(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    pick(Kind::OpenText, owner)
}

/// A file to attach to a message (FR-CTX-09). Core still checks it against the folder grants.
pub fn pick_attachment(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    pick(Kind::OpenAttachment, owner)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    SaveArchive,
    OpenArchive,
    OpenText,
    OpenAttachment,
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

/// The Explorer box with its path field, set to choose a folder.
#[cfg(windows)]
fn folder_box() -> windows::core::Result<windows::Win32::UI::Shell::IFileOpenDialog> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PICKFOLDERS,
    };
    // SAFETY: plain COM calls on the object just made, on the thread that made it.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let options = dialog.GetOptions()?;
        dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)?;
        dialog.SetTitle(windows::core::w!("เลือกโฟลเดอร์ที่จะให้ Lite Code เข้าถึง"))?;
        Ok(dialog)
    }
}

#[cfg(windows)]
fn choose_folder(owner: isize) -> windows::core::Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows::core::HRESULT;
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::SIGDN_FILESYSPATH;
    let dialog = folder_box()?;
    // SAFETY: `owner` is the app's window or zero; the name is freed once, after it is copied.
    unsafe {
        match dialog.Show(Some(HWND(owner as _))) {
            Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
            shown => shown?,
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = std::ffi::OsString::from_wide(name.as_wide()).into();
        CoTaskMemFree(Some(name.0 as _));
        Ok(Some(path))
    }
}

#[cfg(windows)]
fn show_folders(owner: isize) -> Result<Option<PathBuf>, &'static str> {
    in_apartment(|| choose_folder(owner).map_err(|_| "dialog_failed"))
}

/// COM objects made by `work` are gone before the apartment closes.
#[cfg(windows)]
fn in_apartment<T>(work: impl FnOnce() -> T) -> T {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    // SAFETY: paired on this thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let done = work();
    // SAFETY: as above.
    unsafe { CoUninitialize() };
    done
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
fn pick(kind: Kind, owner: isize) -> Result<Option<PathBuf>, &'static str> {
    // A thread of its own: the box wants a single-threaded COM apartment, which workers are not.
    let box_thread = std::thread::spawn(move || show(kind, owner));
    box_thread.join().map_err(|_| "dialog_failed")?
}

#[cfg(windows)]
fn show(kind: Kind, owner: isize) -> Result<Option<PathBuf>, &'static str> {
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
        OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let is_save = kind == Kind::SaveArchive;
    let (filter, extension) = match kind {
        Kind::OpenAttachment => (
            "ข้อความและรูป\0*.txt;*.md;*.csv;*.json;*.log;*.png;*.jpg;*.jpeg;*.gif;*.webp\0ทุกไฟล์\0*.*\0\0",
            "\0",
        ),
        Kind::OpenText => ("Text (*.md;*.txt)\0*.md;*.txt\0\0", "txt\0"),
        _ => ("Lite Code archive (*.jsonl)\0*.jsonl\0\0", "jsonl\0"),
    };
    let (filter, extension) = (wide(filter), wide(extension));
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
fn pick(_kind: Kind, _owner: isize) -> Result<Option<PathBuf>, &'static str> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made and asked for its settings only: it is never shown here.
    #[cfg(windows)]
    #[test]
    fn d10_the_folder_box_is_the_explorer_one_that_picks_folders() {
        use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS};

        // SAFETY: a query on the object just made.
        let options = in_apartment(|| unsafe { folder_box().unwrap().GetOptions().unwrap() });

        assert!(options.contains(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM));
    }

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
