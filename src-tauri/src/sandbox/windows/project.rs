//! A project folder's grant for the sandbox user, set once and kept (D129): a run then changes no
//! ACL. Every change is written to `granted.jsonl` before it is made, so uninstall can take each
//! one off again, newest first. Set again only when what it covers has changed (a new hooks
//! folder, `alternates` appeared) or someone took it off.
//!
//! What the sandbox user gets:
//! - the root: Modify for the user and this root's own write SID (a run's token is restricted to
//!   its roots' SIDs); OWNER RIGHTS Modify, so a file the sandbox user makes and owns does not hand it
//!   WRITE_DAC; the owner Full control, as OWNER RIGHTS would take the owner's own WRITE_DAC away
//!   where nothing else grants it;
//! - each read-only path (`.git` and the rest of `FsRules`): deny every write right;
//! - the writable parts of `.git`: Modify again, except `objects`, where a new file is the
//!   sandbox user's to write (OWNER RIGHTS) and an existing one is read-only, and no folder can be
//!   deleted or renamed away (create-only, row 5 g1, review round 2 item 2);
//! - `objects/info` and `refs`: nothing new may be made in them (`alternates`, `refs/replace`).
use super::account::{self, Account};
use super::acl::{self, Reach, ADD_CHILD, BELOW_ONLY, FILES, FOLDERS, FULL_CONTROL, MODIFY};
use super::acl::{READ_EXECUTE, RENAME_RIGHTS, WRITE_OWNER, WRITE_RIGHTS};
use super::ffi::{DENY_ACCESS, GRANT_ACCESS};
use super::journal::{self, Change};
use super::token;
use super::*;
use std::collections::BTreeMap;

const OWNER_RIGHTS: &str = "S-1-3-4";
const BOTH: u32 = FILES | FOLDERS;
/// FILE_ADD_SUBDIRECTORY alone: `refs/replace` cannot be made, a new ref file still can.
const ADD_FOLDER: u32 = 0x4;

/// Grants `rules`' roots unless that is already done; `progress` hears about a long first grant.
pub fn ensure(account: &Account, rules: &FsRules, progress: &mut dyn FnMut(u64)) -> io::Result<()> {
    let wanted = fingerprint(rules);
    let mut state = State::load();
    for root in &rules.writable_roots {
        let done = state.0.get(root) == Some(&wanted) && still_granted(root);
        if !done {
            grant(account, rules, root, progress)?;
            state.0.insert(root.clone(), wanted.clone());
            state.save()?;
        }
    }
    Ok(())
}

/// Read-only names and repositories already in a project before the run (`.npmrc`, a submodule's
/// `.git`): the root's grant would let the sandbox user write them, and the after-run scan only
/// sees new ones. Each is denied once. A link is left alone: its target is not ours to change, and
/// one put in its place is new to the scan.
pub fn protect_existing(
    account: &Account,
    rules: &FsRules,
    found: &[scan::Suspect],
) -> io::Result<()> {
    let user = account.sid.as_str();
    let existing = found.iter().filter(|s| {
        matches!(s.kind, scan::Kind::ReadOnly | scan::Kind::RepoPart)
            // `grant` has set these and what git needs inside them (a `.bare` repository).
            && !rules.read_only_subpaths.iter().any(|p| s.path.starts_with(p))
            && !s.path.is_symlink()
    });
    for suspect in existing {
        if !is_denied(&suspect.path, user)? {
            set(&suspect.path, &[(user, DENY_ACCESS, WRITE_RIGHTS, BOTH)])?;
        }
    }
    Ok(())
}

/// Whether `sid` is denied `WRITE_RIGHTS`; `RENAME_RIGHTS` alone is not enough. Of the entries
/// `grant` makes, only the first holds WRITE_OWNER (`WO`).
pub fn is_denied(path: &Path, sid: &str) -> io::Result<bool> {
    let dacl = acl::sddl(path, ffi::DACL_SECURITY_INFORMATION)?;
    let end = format!(";{sid})");
    Ok(dacl
        .split('(')
        .any(|e| e.starts_with("D;") && e.contains("WO;") && e.trim_end().ends_with(&end)))
}

/// The paths the grant depends on, as they are now.
fn fingerprint(rules: &FsRules) -> String {
    let paths = rules
        .read_only_subpaths
        .iter()
        .chain(&rules.writable_in_git)
        .chain(&rules.git_objects_create_only);
    let present: Vec<String> = paths
        .map(|p| format!("{}={}", p.display(), p.exists()))
        .collect();
    present.join("|")
}

fn still_granted(root: &Path) -> bool {
    let dacl = acl::sddl(root, ffi::DACL_SECURITY_INFORMATION).unwrap_or_default();
    dacl.contains(&account::root_write_sid(root))
}

fn grant(
    account: &Account,
    rules: &FsRules,
    root: &Path,
    progress: &mut dyn FnMut(u64),
) -> io::Result<()> {
    remove_leftover_low_label(root)?;
    let write = account::root_write_sid(root);
    let (user, write) = (account.sid.as_str(), write.as_str());
    let owner = token::user_sid_text()?;
    let mut root_entries = vec![
        (user, GRANT_ACCESS, MODIFY, BOTH),
        (write, GRANT_ACCESS, MODIFY, BOTH),
        (OWNER_RIGHTS, GRANT_ACCESS, MODIFY, BOTH),
    ];
    let mut undo = vec![user, write, OWNER_RIGHTS];
    if !has_own_entry(root, &owner) {
        root_entries.push((&owner, GRANT_ACCESS, FULL_CONTROL, BOTH));
        undo.push(&owner);
    }
    record(root, &undo, Reach::Tree)?;
    acl::add_with_progress(root, &root_entries, progress)?;
    let inside = |p: &&PathBuf| p.starts_with(root) && p.exists();
    for path in rules.read_only_subpaths.iter().filter(inside) {
        set(path, &[(user, DENY_ACCESS, WRITE_RIGHTS, BOTH)])?;
    }
    let objects: Vec<&PathBuf> = rules
        .git_objects_create_only
        .iter()
        .filter(inside)
        .collect();
    for path in rules.writable_in_git.iter().filter(inside) {
        if !objects.contains(&path) {
            set(path, &[(user, GRANT_ACCESS, MODIFY, BOTH)])?;
            here(path, &[(user, DENY_ACCESS, RENAME_RIGHTS, 0)])?;
        }
    }
    for path in objects {
        create_only(path, user)?;
    }
    Ok(())
}

/// `objects`: add files and folders, read everything, write only what the sandbox user made.
fn create_only(objects: &Path, user: &str) -> io::Result<()> {
    let info = objects.join("info");
    if !info.exists() {
        let made = Change {
            created: vec![info.clone()],
            ..Change::at(&info, Reach::Here)
        };
        journal::record_to(&granted_file(), &made)?;
        std::fs::create_dir(&info)?;
    }
    set(
        objects,
        &[
            (user, GRANT_ACCESS, READ_EXECUTE | ADD_CHILD, FOLDERS),
            (user, GRANT_ACCESS, READ_EXECUTE, FILES | BELOW_ONLY),
            (OWNER_RIGHTS, GRANT_ACCESS, MODIFY, FILES | BELOW_ONLY),
            (user, DENY_ACCESS, RENAME_RIGHTS, FOLDERS),
        ],
    )?;
    here(&objects.join("info"), &[(user, DENY_ACCESS, ADD_CHILD, 0)])?;
    let refs = objects.with_file_name("refs");
    if refs.is_dir() {
        here(&refs, &[(user, DENY_ACCESS, ADD_FOLDER, 0)])?;
    }
    Ok(())
}

fn set(path: &Path, entries: &[acl::Entry]) -> io::Result<()> {
    let sids: Vec<&str> = entries.iter().map(|e| e.0).collect();
    record(path, &sids, Reach::Tree)?;
    acl::add_inherited(path, entries)
}

fn here(path: &Path, entries: &[(&str, u32, u32, u32)]) -> io::Result<()> {
    let sids: Vec<&str> = entries.iter().map(|e| e.0).collect();
    record(path, &sids, Reach::Here)?;
    let plain: Vec<(&str, u32, u32)> = entries.iter().map(|&(s, m, r, _)| (s, m, r)).collect();
    acl::add(path, &plain, Reach::Here)
}

fn has_own_entry(path: &Path, sid: &str) -> bool {
    let dacl = acl::sddl(path, ffi::DACL_SECURITY_INFORMATION).unwrap_or_default();
    dacl.split('(').any(|e| {
        e.ends_with(&format!(";{sid})")) && !e.split(';').nth(1).unwrap_or("").contains("ID")
    })
}

fn record(path: &Path, sids: &[&str], reach: Reach) -> io::Result<()> {
    let change = Change {
        sids: sids.iter().map(|s| s.to_string()).collect(),
        ..Change::at(path, reach)
    };
    journal::record_to(&granted_file(), &change)
}

/// In ProgramData, which the sandbox user may read but not write (`setup`).
pub fn granted_file() -> PathBuf {
    account::shared_folder().join("granted.jsonl")
}

/// A Low label an older Lite Code left on the root (rounds 2–4 labelled each run). Taking it off
/// needs WRITE_OWNER, which the owner of a folder under `C:\` may lack, so Lite Code's logon
/// session holds it for the moment.
fn remove_leftover_low_label(root: &Path) -> io::Result<()> {
    if !acl::own_label(root)?.contains(";;;LW)") {
        return Ok(());
    }
    let logon = token::logon_sid_text()?;
    acl::add(root, &[(&logon, GRANT_ACCESS, WRITE_OWNER)], Reach::Tree)?;
    let removed = acl::remove_label(root);
    acl::revoke(root, &[&logon])?;
    removed
}

/// Root → fingerprint of what its grant covered.
struct State(BTreeMap<PathBuf, String>);

impl State {
    fn file() -> PathBuf {
        account::shared_folder().join("granted-state.json")
    }

    fn load() -> Self {
        let read = std::fs::read(Self::file()).ok();
        let map = read.and_then(|b| serde_json::from_slice(&b).ok());
        Self(map.unwrap_or_default())
    }

    /// Folders that are gone (test folders) are dropped.
    fn save(&mut self) -> io::Result<()> {
        self.0.retain(|root, _| root.exists());
        std::fs::write(Self::file(), serde_json::to_vec(&self.0)?)
    }
}

/// Takes every recorded grant off, newest first (uninstall).
pub fn ungrant_all() {
    journal::undo_file(&granted_file());
    let _ = std::fs::remove_file(State::file());
}
