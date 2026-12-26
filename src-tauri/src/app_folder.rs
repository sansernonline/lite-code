//! The folder Lite Code runs from. Whoever writes there chooses what runs next, at setup with
//! administrator rights, so no file tool, grant or sandbox may write it (D169).
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn folder() -> Option<&'static PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    let found = || {
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        exe.parent().map(Path::to_path_buf)
    };
    FOLDER.get_or_init(found).as_ref()
}

/// `real` is that folder or in it; both are canonical.
pub fn holds(real: &Path) -> bool {
    folder().is_some_and(|folder| real.starts_with(folder))
}

/// A folder a run could write through which the program's folder is reached, or one inside it.
pub fn overlaps(root: &Path) -> bool {
    holds(root) || folder().is_some_and(|folder| folder.starts_with(root))
}

pub const RUN_REFUSED: &str = "โฟลเดอร์นี้มีตัวโปรแกรม Lite Code อยู่ จึงให้คำสั่งเขียนไม่ได้ — เลือกโฟลเดอร์โปรเจกต์ที่ไม่ครอบและไม่อยู่ในโฟลเดอร์ของโปรแกรม";

#[cfg(test)]
mod tests {
    use super::*;

    fn here() -> std::path::PathBuf {
        let exe = std::env::current_exe().unwrap().canonicalize().unwrap();
        exe.parent().unwrap().to_path_buf()
    }

    #[test]
    fn d55_the_running_programs_folder_is_held_from_both_sides() {
        let folder = here();

        assert!(holds(&folder) && holds(&folder.join("userenv.dll")));
        assert!(!holds(folder.parent().unwrap()));
        assert!(overlaps(folder.parent().unwrap()) && overlaps(&folder.join("x")));
        assert!(!overlaps(&std::env::temp_dir().canonicalize().unwrap()));
    }

    #[test]
    fn d55_no_grant_and_no_sandbox_root_covers_the_program() {
        let grant = crate::fs::Grants::default().create(
            crate::fs::NewGrant {
                path: &here(),
                level: crate::fs::GrantLevel::RwAsk,
                expiry: crate::fs::GrantExpiry::UntilRevoked,
                conversation_id: None,
                local_only: false,
            },
            0,
        );
        let above = here().parent().unwrap().to_path_buf();

        assert!(grant.is_err());
        assert!(crate::sandbox::WriteRoots::new(&[here()]).is_err());
        assert!(crate::sandbox::WriteRoots::new(&[above]).is_err());
    }

    /// The flag is in the image the linker made: DLLs named in it come from System32 only.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn d55_the_built_program_loads_its_imports_from_system32_only() {
        let image = std::fs::read(std::env::current_exe().unwrap()).unwrap();

        assert_eq!(dependent_load_flags(&image), 0x800);
    }

    /// `DependentLoadFlags` of a 64-bit image's load configuration.
    #[cfg(all(windows, target_env = "msvc"))]
    fn dependent_load_flags(image: &[u8]) -> u16 {
        let word = |at: usize| u16::from_le_bytes(image[at..at + 2].try_into().unwrap());
        let long = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap()) as usize;
        let header = long(0x3c);
        let optional = header + 24;
        let config = long(optional + 112 + 10 * 8);
        let sections = optional + usize::from(word(header + 20));
        let file_offset = (0..usize::from(word(header + 6)))
            .map(|i| sections + i * 40)
            .find(|&s| (long(s + 12)..long(s + 12) + long(s + 16)).contains(&config))
            .map(|s| config - long(s + 12) + long(s + 20))
            .expect("no load configuration");
        word(file_offset + 0x4e)
    }
}
