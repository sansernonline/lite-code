use super::{Result, StoreError};
use crate::keychain::{Secret, SecretStore};
use rusqlite::Connection;
use zeroize::Zeroizing;

// Entry names from DATA-DICTIONARY 9.1; `.next` holds a new key only while a rotation is in flight.
pub const DB_KEY: &str = "db/master-key";
pub const DB_KEY_NEXT: &str = "db/master-key.next";
const KEY_BYTES: usize = 32;
const HEX: &[u8; 16] = b"0123456789abcdef";

/// 256 random bits from the OS, hex encoded for SQLCipher's raw-key form (no passphrase derivation needed).
pub fn generate() -> Result<Secret> {
    let mut bytes = Zeroizing::new([0u8; KEY_BYTES]);
    getrandom::fill(bytes.as_mut()).map_err(|_| StoreError::Failed)?;
    let mut hex = String::with_capacity(KEY_BYTES * 2);
    for b in bytes.iter() {
        hex.push(HEX[(b >> 4) as usize] as char);
        hex.push(HEX[(b & 0xf) as usize] as char);
    }
    Ok(Secret::new(hex))
}

/// The key for this database; a new one only when the database does not exist yet.
pub fn load_or_create(secrets: &dyn SecretStore, db_exists: bool) -> Result<Secret> {
    if let Some(key) = secrets.get(DB_KEY)? {
        return Ok(key);
    }
    if db_exists {
        return Err(StoreError::KeyMissing);
    }
    let key = generate()?;
    secrets.set(DB_KEY, key.expose())?;
    Ok(key)
}

/// The audit chain key (see audit_log.rs). A missing one is created: rows chained under a lost key
/// then fail verification, which is the point.
pub fn load_or_create_audit(secrets: &dyn SecretStore) -> Result<Secret> {
    if let Some(key) = secrets.get(super::AUDIT_KEY)? {
        return Ok(key);
    }
    let key = generate()?;
    secrets.set(super::AUDIT_KEY, key.expose())?;
    Ok(key)
}

// Pinned so a SQLCipher upgrade with new defaults still opens databases written today (v4: HMAC-SHA512, 4 KiB pages).
const CIPHER_SETTINGS: &str = "PRAGMA cipher_compatibility = 4;";

/// Unlocks `conn`; a wrong key surfaces here as `KeyMismatch`, not on a later query.
pub fn unlock(conn: &Connection, key: &Secret) -> Result<()> {
    conn.execute_batch(&pragma("key", key)?)?;
    conn.execute_batch(CIPHER_SETTINGS)?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    Ok(())
}

pub fn rekey(conn: &Connection, key: &Secret) -> Result<()> {
    conn.execute_batch(&pragma("rekey", key)?)?;
    Ok(())
}

/// After a rotation cut off between `rekey` and saving the key, the database opens only with `.next`.
pub fn unlock_with_pending_rotation(conn: &Connection, secrets: &dyn SecretStore) -> Result<()> {
    let next = secrets.get(DB_KEY_NEXT)?.ok_or(StoreError::KeyMismatch)?;
    unlock(conn, &next)?;
    secrets.set(DB_KEY, next.expose())?;
    secrets.delete(DB_KEY_NEXT)?;
    Ok(())
}

// The key is checked as hex first, so a tampered keychain entry cannot inject SQL.
fn pragma(name: &str, key: &Secret) -> Result<Zeroizing<String>> {
    let hex = key.expose();
    if hex.len() != KEY_BYTES * 2 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(StoreError::KeyMismatch);
    }
    // Sized up front so building it never reallocates and leaves an unwiped copy behind.
    let mut sql = Zeroizing::new(String::with_capacity(name.len() + hex.len() + 20));
    for part in ["PRAGMA ", name, " = \"x'", hex, "'\";"] {
        sql.push_str(part);
    }
    Ok(sql)
}
