//! Client cache backup boundary (Phase 5): manual encrypted export,
//! validation, and the guarded-restore precondition. Export uses the
//! SQLCipher-safe method verified in Phase 3 — WAL checkpoint into the
//! main file, then a byte copy of the encrypted file (the SQLite
//! online-backup API refuses encrypted databases). Server-side DB backups
//! at S4 must use an equivalent SQLCipher-compatible method. Restore
//! itself is owned by the command-layer DbState (it must swap the live
//! connection); this module owns the safety rule: never restore over a
//! non-empty outbox, whose unsynced ops would be lost.

use std::path::Path;

use rusqlite::Connection;
use serde::Serialize;

use crate::core::persistence::{open_encrypted, user_version};
use crate::core::sync;
use crate::error::{AppError, AppResult, ErrorKind};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BackupInfo {
    pub schema_version: u32,
    pub integrity_ok: bool,
    pub project_count: i64,
    pub task_count: i64,
    pub note_count: i64,
}

fn io_err(context: &str, e: std::io::Error) -> AppError {
    AppError::new(ErrorKind::Io, format!("{context}: {e}"))
}

/// Export an encrypted snapshot of the cache to `dest`. Refuses to
/// overwrite an existing destination (backups are dated copies, D-024).
pub fn export_cache(conn: &Connection, source_path: &Path, dest: &Path) -> AppResult<()> {
    if dest.exists() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "backup destination already exists",
        ));
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| io_err("create backup folder", e))?;
        }
    }
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    std::fs::copy(source_path, dest).map_err(|e| io_err("copy cache backup", e))?;
    Ok(())
}

/// Open a backup with the cache key and report integrity + schema + counts.
/// A wrong key or corrupt file is a typed error, never a silent pass.
pub fn validate_backup(path: &Path, key: &[u8; 32]) -> AppResult<BackupInfo> {
    let conn = open_encrypted(path, key)?;
    let integrity: String =
        conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" {
        return Err(AppError::new(
            ErrorKind::Db,
            format!("backup integrity check failed: {integrity}"),
        ));
    }
    let count = |table: &str| -> AppResult<i64> {
        Ok(conn.query_row(
            &format!("SELECT count(*) FROM {table} WHERE deleted_at IS NULL"),
            [],
            |r| r.get(0),
        )?)
    };
    Ok(BackupInfo {
        schema_version: user_version(&conn)?,
        integrity_ok: true,
        project_count: count("project")?,
        task_count: count("task")?,
        note_count: count("note")?,
    })
}

/// Restore precondition: the durable outbox must be empty, otherwise
/// unsynced local writes would be destroyed by replacing the cache.
pub fn ensure_restore_allowed(conn: &Connection) -> AppResult<()> {
    if sync::pending_count(conn)? > 0 {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "cannot restore cache while the outbox has pending operations",
        ));
    }
    Ok(())
}
