//! Pure editor storage planning tests (E4): snapshot/backup names, strict
//! parsing, and oldest-first pruning under count/byte caps.

use ngworkbench_lib::core::editor_plan::{
    backup_file_name, parse_backup_name, parse_snapshot_name, plan_prune, snapshot_file_name,
    StorageEntry,
};

#[test]
fn snapshot_and_backup_names_round_trip_and_reject_other_text() {
    let name = snapshot_file_name(1_700_000_000_000, 3, "save").unwrap();
    assert_eq!(name, "1700000000000-r3-save.snapshot");
    let parsed = parse_snapshot_name(&name).unwrap();
    assert_eq!(parsed.saved_at_ms, 1_700_000_000_000);
    assert_eq!(parsed.revision, 3);
    assert_eq!(parsed.source, "save");
    assert!(parse_snapshot_name("1700000000000-r4-restore.snapshot").is_some());
    assert!(parse_snapshot_name("1700000000000-r0-duplicate.snapshot").is_some());

    // Unknown sources, missing parts, negative numbers, and extra dashes fail.
    assert!(snapshot_file_name(1, 1, "other").is_none());
    assert!(snapshot_file_name(-1, 1, "save").is_none());
    assert!(snapshot_file_name(1, -1, "save").is_none());
    assert!(parse_snapshot_name("save.snapshot").is_none());
    assert!(parse_snapshot_name("1-r2-other.snapshot").is_none());
    assert!(parse_snapshot_name("1-r2-save.txt").is_none());
    assert!(parse_snapshot_name("1-r2-save.snapshot").is_some());
    assert!(parse_snapshot_name("1-r2-save-extra.snapshot").is_none());
    assert!(parse_snapshot_name("1-rx-save.snapshot").is_none());
    assert!(parse_snapshot_name("-1-r2-save.snapshot").is_none());
    assert!(parse_snapshot_name("1700000000000-r2-save.snapshot.bak").is_none());

    let back = backup_file_name(1_700_000_000_000, 7).unwrap();
    assert_eq!(back, "1700000000000-r7.bak");
    assert_eq!(parse_backup_name(&back), Some((1_700_000_000_000, 7)));
    assert!(backup_file_name(-1, 7).is_none());
    assert!(parse_backup_name("1700000000000-r7.txt").is_none());
    assert!(parse_backup_name("1700000000000.bak").is_none());
    assert!(parse_backup_name("1700000000000-r7-extra.bak").is_none());
}

fn entry(name: &str, bytes: u64, protected: bool) -> StorageEntry {
    StorageEntry {
        name: name.to_string(),
        bytes,
        protected,
    }
}

#[test]
fn prune_plan_removes_oldest_first_for_count_and_bytes_and_keeps_newest() {
    let entries = vec![
        entry("a", 10, false),
        entry("b", 10, false),
        entry("c", 10, false),
        entry("d", 10, false),
    ];
    // Count cap: keep 2 → the two oldest go, the newest stays.
    let (removed, report) = plan_prune(&entries, 2, 1000);
    assert_eq!(removed, vec!["a".to_string(), "b".to_string()]);
    assert!(!report.over());
    // Byte cap: 40 bytes total, cap 25 → remove oldest until ≤25 (3 entries = 30, 2 = 20).
    let (removed, report) = plan_prune(&entries, 10, 25);
    assert_eq!(removed, vec!["a".to_string(), "b".to_string()]);
    assert!(!report.over());
    // Under both caps: nothing removed.
    let (removed, report) = plan_prune(&entries, 4, 40);
    assert!(removed.is_empty());
    assert!(!report.over());
    // Protected entries are skipped but count towards size.
    let entries = vec![
        entry("a", 10, false),
        entry("b", 10, true),
        entry("c", 10, false),
    ];
    let (removed, report) = plan_prune(&entries, 1, 1000);
    assert_eq!(removed, vec!["a".to_string()]);
    // c is the newest and stays; b is protected; count is still 2 > 1.
    assert_eq!(report.over_count, 1);
    assert!(report.over());
    // The newest entry can never be removed; if it alone exceeds the byte
    // cap, the overage is reported instead of removing it. Entries are sorted
    // oldest first, so the newest is last.
    let entries = vec![entry("old", 5, false), entry("only", 100, false)];
    let (removed, report) = plan_prune(&entries, 10, 10);
    assert_eq!(removed, vec!["old".to_string()]);
    assert_eq!(report.over_bytes, 90);
    assert_eq!(report.over_count, 0);
    assert!(report.over());
}
