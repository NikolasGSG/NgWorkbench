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

/// Latest client cache schema version (number of applied migrations).
pub const LATEST_SCHEMA_VERSION: u32 = 16;

const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/0001_initial.sql"),
    include_str!("../../migrations/0002_settings_window.sql"),
    include_str!("../../migrations/0003_search_backup.sql"),
    include_str!("../../migrations/0004_relocalize.sql"),
    include_str!("../../migrations/0005_rules.sql"),
    include_str!("../../migrations/0006_saved_views.sql"),
    include_str!("../../migrations/0007_recurrence.sql"),
    include_str!("../../migrations/0008_containers.sql"),
    include_str!("../../migrations/0009_research_sources.sql"),
    include_str!("../../migrations/0010_build_studio.sql"),
    include_str!("../../migrations/0011_container_activity.sql"),
    include_str!("../../migrations/0012_research_upgrade.sql"),
    include_str!("../../migrations/0013_build_ai_chat.sql"),
    include_str!("../../migrations/0014_container_library.sql"),
    include_str!("../../migrations/0015_container_search.sql"),
    include_str!("../../migrations/0016_operate_studio.sql"),
];

/// Current schema version stored in the database header.
pub fn user_version(conn: &Connection) -> AppResult<u32> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(v as u32)
}

/// Open the encrypted client cache and bring it to the latest schema version.
/// Forward-only migrations; an automatic safety copy is made before upgrading
/// an existing store (D-007 / D-017 / D-030). A fresh store needs no copy.
pub fn open_cache(path: &Path, key: &[u8]) -> AppResult<Connection> {
    let conn = open_encrypted(path, key)?;
    conn.execute_batch("PRAGMA journal_mode=WAL;")?;
    let current = user_version(&conn)?;
    if current < LATEST_SCHEMA_VERSION {
        if current > 0 {
            safety_copy(&conn, path)?;
        }
        apply_migrations(&conn, current)?;
    }
    Ok(conn)
}

fn safety_copy(conn: &Connection, path: &Path) -> AppResult<()> {
    // SQLCipher forbids the SQLite online-backup API (it bypasses the page
    // codec). Checkpoint the WAL into the main file, then byte-copy the
    // encrypted file — a valid snapshot openable with the same key.
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    let stamp = crate::core::domain::now_ms();
    let backup = path.with_extension(format!("safety-{stamp}.db"));
    std::fs::copy(path, &backup)?;
    Ok(())
}

fn apply_migrations(conn: &Connection, current: u32) -> AppResult<()> {
    for (idx, sql) in MIGRATIONS.iter().enumerate() {
        let version = (idx + 1) as u32;
        if version <= current {
            continue;
        }
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}