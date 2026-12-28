use std::path::Path;

use rusqlite::Connection;

use crate::error::AppResult;

/// Open (or create) a SQLCipher-encrypted SQLite connection and apply a raw
/// 32-byte key. The key is supplied by the caller (Keychain on the client,
/// 0600 service-owned file on the server); this module never generates or
/// persists keys. Key handling details are finalized in Phase 3 (O-09 / D-025).
pub fn open_encrypted(path: &Path, key: &[u8]) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    let hex = hex_encode(key);
    // SQLCipher raw-key form; must run before any other statement.
    conn.execute_batch(&format!("PRAGMA key = \"x'{hex}\";"))?;
    // Force a read so a wrong key fails here rather than on first use.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    })?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(conn)
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}