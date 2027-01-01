//! Pure planning rules for editor storage (E4): snapshot and backup file
//! names, strict name parsing, and oldest-first pruning under count and byte
//! caps (docs/editors-upgrade-plan.md §6.4). No I/O.

/// Snapshot source tags written into snapshot file names (§6.4).
pub const SOURCE_SAVE: &str = "save";
pub const SOURCE_RESTORE: &str = "restore";
pub const SOURCE_DUPLICATE: &str = "duplicate";

/// Snapshot sources accepted in file names.
pub const SNAPSHOT_SOURCES: [&str; 3] = [SOURCE_SAVE, SOURCE_RESTORE, SOURCE_DUPLICATE];

/// Retention caps (§6.4, defined once here).
pub const VERSION_KEEP: usize = 50;
pub const VERSION_MAX_BYTES: u64 = 32 * 1024 * 1024;
pub const BACKUP_KEEP: usize = 10;
pub const BACKUP_MAX_BYTES: u64 = 20 * 1024 * 1024;
pub const GLOBAL_MAX_BYTES: u64 = 512 * 1024 * 1024;

/// Parsed snapshot file name: `<savedAtMs>-r<revision>-<source>.snapshot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotName {
    pub saved_at_ms: i64,
    pub revision: i64,
    pub source: String,
}

pub fn is_snapshot_source(source: &str) -> bool {
    SNAPSHOT_SOURCES.contains(&source)
}

/// Snapshot file name, or None for invalid time, revision, or source.
pub fn snapshot_file_name(saved_at_ms: i64, revision: i64, source: &str) -> Option<String> {
    if saved_at_ms < 0 || revision < 0 || !is_snapshot_source(source) {
        return None;
    }
    Some(format!("{saved_at_ms}-r{revision}-{source}.snapshot"))
}

/// Parse a snapshot file name strictly; anything else returns None.
pub fn parse_snapshot_name(name: &str) -> Option<SnapshotName> {
    let stem = name.strip_suffix(".snapshot")?;
    let (time, rest) = stem.split_once("-r")?;
    let (rev, source) = rest.split_once('-')?;
    if !is_snapshot_source(source) || !all_digits(time) || !all_digits(rev) {
        return None;
    }
    Some(SnapshotName {
        saved_at_ms: time.parse().ok()?,
        revision: rev.parse().ok()?,
        source: source.to_string(),
    })
}

/// Backup file name: `<timeMs>-r<revision>.bak`.
pub fn backup_file_name(time_ms: i64, revision: i64) -> Option<String> {
    if time_ms < 0 || revision < 0 {
        return None;
    }
    Some(format!("{time_ms}-r{revision}.bak"))
}

/// Parse a backup file name strictly; anything else returns None.
pub fn parse_backup_name(name: &str) -> Option<(i64, i64)> {
    let stem = name.strip_suffix(".bak")?;
    let (time, rev) = stem.split_once("-r")?;
    if !all_digits(time) || !all_digits(rev) {
        return None;
    }
    Some((time.parse().ok()?, rev.parse().ok()?))
}

fn all_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

/// One stored file considered for pruning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageEntry {
    pub name: String,
    pub bytes: u64,
    /// Protected entries are never removed (for example the newest version).
    pub protected: bool,
}

/// What pruning left behind: byte overage and count overage (both 0 when the
/// caps are met).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PruneReport {
    pub over_bytes: u64,
    pub over_count: usize,
}

impl PruneReport {
    pub fn over(&self) -> bool {
        self.over_bytes > 0 || self.over_count > 0
    }
}

/// Oldest-first removal plan. `entries` must be sorted oldest first. Removes
/// entries while the count is above `keep` or the total size is above
/// `max_bytes`. Protected entries and the newest entry (the last one) are
/// never removed. Returns the names to remove (oldest first) and the overage
/// that remains after those removals.
pub fn plan_prune(entries: &[StorageEntry], keep: usize, max_bytes: u64) -> (Vec<String>, PruneReport) {
    let mut removed = Vec::new();
    let mut total: u64 = entries.iter().map(|e| e.bytes).sum();
    let mut count = entries.len();
    let last = entries.len().saturating_sub(1);
    for (idx, entry) in entries.iter().enumerate() {
        if count <= keep && total <= max_bytes {
            break;
        }
        if entry.protected || (count > 0 && idx == last) {
            continue;
        }
        removed.push(entry.name.clone());
        total = total.saturating_sub(entry.bytes);
        count -= 1;
    }
    let report = PruneReport {
        over_bytes: total.saturating_sub(max_bytes),
        over_count: count.saturating_sub(keep),
    };
    (removed, report)
}
