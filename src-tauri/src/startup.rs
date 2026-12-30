//! Opens the encrypted store at start and clears what a crashed run left behind.
use crate::dialog;
use crate::keychain::{app_secret_store, SecretStore};
use crate::providers::remove_unfinished;
use crate::sandbox::platform_backend;
use crate::store::{Store, StoreError};
use crate::tools::Toolbox;
use std::fs::{File, OpenOptions};
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use tauri::Emitter;
use tauri::Manager;

/// Held for as long as the app runs.
struct OnlyInstance(#[allow(dead_code)] File);

pub fn open_app_data(app: &tauri::App) {
    let Ok(dir) = app.path().app_local_data_dir() else {
        fail(StoreError::Failed, Path::new("AppData"));
    };
    let (store, lock) = open(&dir, &app_secret_store()).unwrap_or_else(|e| fail(e, &dir));
    app.manage(store);
    let checkpoints = dir.join("checkpoints");
    if lock.is_some() {
        // Their index lived in the memory of the last run.
        let _ = std::fs::remove_dir_all(&checkpoints);
        crate::memory::command::clear_at_start(&dir);
    }
    let tools = Toolbox::new(platform_backend(), checkpoints);
    let screen = app.handle().clone();
    tools.on_events(Arc::new(move |event, payload| {
        let _ = screen.emit(event, payload);
    }));
    let asking = app.handle().clone();
    tools.on_command(Arc::new(move |question| {
        crate::brain::command::risk_advice(&asking, question)
    }));
    if let Ok(store) = app.state::<Mutex<Store>>().lock() {
        tools.restore_grants(&store);
    }
    app.manage(tools);
    if let Some(lock) = lock {
        app.manage(OnlyInstance(lock));
    }
}

/// The lock is `None` when another instance runs: its unfinished adds are left alone.
fn open(dir: &Path, secrets: &dyn SecretStore) -> Result<(Mutex<Store>, Option<File>), StoreError> {
    std::fs::create_dir_all(dir)?;
    let store = Mutex::new(Store::open(&dir.join("lite-code.db"), secrets)?);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("app.lock"))?;
    if lock.try_lock().is_err() {
        return Ok((store, None));
    }
    // A failed clean-up must not stop the app; the record stays and is tried again next start.
    let _ = remove_unfinished(&store, secrets);
    if let Ok(store) = store.lock() {
        let _ = store.recover_interrupted();
    }
    Ok((store, Some(lock)))
}

/// What the user can do about it; never a key or a file's content.
fn advice(error: StoreError) -> &'static str {
    match error {
        StoreError::SchemaTooNew => "ฐานข้อมูลนี้สร้างโดย Lite Code รุ่นใหม่กว่า ให้ติดตั้งรุ่นล่าสุดแล้วเปิดอีกครั้ง",
        StoreError::KeyMissing => {
            "ไม่พบกุญแจฐานข้อมูลใน Windows Credential Manager ให้เปิดด้วยผู้ใช้ Windows คนเดิมบนเครื่องเดิม \
             ถ้ากุญแจหายจริง ให้ย้าย lite-code.db ไปเก็บไว้ที่อื่นก่อน (ข้อมูลในไฟล์นั้นจะอ่านไม่ได้)"
        }
        StoreError::KeyMismatch => {
            "กุญแจใน Windows Credential Manager ไม่ตรงกับไฟล์นี้ หรือไฟล์เสียหาย \
             ให้นำไฟล์ lite-code.db ที่ใช้กับผู้ใช้ Windows นี้กลับมา"
        }
        StoreError::MigrationTampered => {
            "โครงสร้างฐานข้อมูลไม่ตรงกับที่แอปสร้างไว้ ให้กู้จากไฟล์ lite-code.db.bak-v หรือจากข้อมูลสำรองของคุณ"
        }
        StoreError::Keychain(_) => {
            "เข้าถึง Windows Credential Manager ไม่ได้ ให้ออกจากระบบ Windows แล้วเข้าใหม่"
        }
        StoreError::Io(_) => "เข้าถึงโฟลเดอร์ข้อมูลไม่ได้ ตรวจว่าโฟลเดอร์เปิดได้ มีสิทธิ์เขียน และดิสก์ไม่เต็ม",
        _ => "ปิดโปรแกรมอื่นที่อาจเปิดไฟล์นี้อยู่ แล้วเปิดแอปอีกครั้ง",
    }
}

/// No store, no app: it never carries on with an empty database in place of the user's.
fn fail(error: StoreError, dir: &Path) -> ! {
    dialog::error(&format!(
        "เปิดฐานข้อมูลของ Lite Code ไม่ได้ ({error})\nโฟลเดอร์: {}\n\n{}\n\n\
         ไม่มีการลบหรือสร้างฐานข้อมูลใหม่แทนของเดิม",
        dir.display(),
        advice(error)
    ));
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::KeychainError;
    use crate::providers::{add_connection, NewConnection};
    use crate::store::tests::{MemoryStore, TempDir, DB_KEY};

    fn unfinished_add(store: &Mutex<Store>) {
        let new = NewConnection {
            name: "n".into(),
            dialect: "openai_compat".into(),
            base_url: "https://api.example.com".into(),
            preset_id: None,
        };
        add_connection(store, &MemoryStore::default(), new, |_| true).unwrap();
    }

    fn count(store: &Mutex<Store>) -> usize {
        store.lock().unwrap().connections().unwrap().len()
    }

    #[test]
    fn nfr_sec_01_only_the_first_instance_clears_unfinished_adds() {
        let (dir, secrets) = (TempDir::new("startup"), MemoryStore::default());
        let (first, lock) = open(&dir.0, &secrets).unwrap();
        unfinished_add(&first);

        let (second, second_lock) = open(&dir.0, &secrets).unwrap();
        assert!(second_lock.is_none());
        assert_eq!(count(&second), 1);

        drop((first, second, lock));
        let (next, _lock) = open(&dir.0, &secrets).unwrap();
        assert_eq!(count(&next), 0);
    }

    #[test]
    fn nfr_rel_01_13b_the_next_start_ends_a_turn_a_crash_left_running() {
        let (dir, secrets) = (TempDir::new("crashed-turn"), MemoryStore::default());
        let (first, lock) = open(&dir.0, &secrets).unwrap();
        let id = first.lock().unwrap().new_conversation("t").unwrap();
        let question = r#"[{"type":"text","text":"q"}]"#;
        first.lock().unwrap().start_turn(&id, question).unwrap();
        let status = |store: &Mutex<Store>| {
            let traces = store.lock().unwrap().turn_traces(&id).unwrap();
            traces[0].status.clone()
        };

        let (second, second_lock) = open(&dir.0, &secrets).unwrap();
        assert!(second_lock.is_none());
        assert_eq!(status(&second), "running");

        drop((first, second, lock));
        let (next, _lock) = open(&dir.0, &secrets).unwrap();
        assert_eq!(status(&next), "error");
    }

    #[test]
    fn nfr_sec_03_each_store_error_gets_its_own_advice() {
        let cases = [
            (StoreError::SchemaTooNew, "รุ่นใหม่"),
            (StoreError::KeyMissing, "ไม่พบกุญแจ"),
            (StoreError::KeyMismatch, "ไม่ตรง"),
            (StoreError::MigrationTampered, ".bak-v"),
            (
                StoreError::Keychain(KeychainError::Unavailable),
                "Credential Manager",
            ),
            (
                StoreError::Io(std::io::ErrorKind::PermissionDenied),
                "สิทธิ์เขียน",
            ),
            (StoreError::Failed, "อีกครั้ง"),
        ];
        let texts: std::collections::BTreeSet<_> = cases.map(|(e, _)| advice(e)).into();

        for (error, expected) in cases {
            assert!(
                advice(error).contains(expected),
                "{error}: {}",
                advice(error)
            );
        }
        assert_eq!(texts.len(), cases.len(), "two errors share one text");
    }

    #[test]
    fn nfr_sec_03_a_database_whose_key_is_gone_is_an_error_not_a_new_database() {
        let (dir, secrets) = (TempDir::new("nokey"), MemoryStore::default());
        drop(open(&dir.0, &secrets).unwrap());
        let before = std::fs::read(dir.db()).unwrap();
        secrets.delete(DB_KEY).unwrap();

        let opened = open(&dir.0, &secrets);

        assert!(matches!(opened, Err(StoreError::KeyMissing)));
        assert_eq!(std::fs::read(dir.db()).unwrap(), before);
    }
}
