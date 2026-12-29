//! Phase 3 sync contract (D-018 / §19) against a local MockHost: op format,
//! push ack + revision adoption, idempotent replay, stale-base conflict journal
//! (both versions kept), pull cursor, version negotiation. No network.

use std::path::PathBuf;

use ngworkbench_lib::core::domain::Project;
use ngworkbench_lib::core::persistence::{open_cache, LATEST_SCHEMA_VERSION};
use ngworkbench_lib::core::repositories::{create_project, get_project};
use ngworkbench_lib::core::sync::{
    self, conflict_count, get_cursor, negotiate, pending_count, pull_changes, push_pending,
    require_compatible, ApplyOutcome, HostApi, MockHost, Op, PROTOCOL_VERSION,
};
use ngworkbench_lib::error::ErrorKind;
use serde_json::json;

const KEY: [u8; 32] = [8u8; 32];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-sync-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    p
}

fn host() -> MockHost {
    MockHost::new(PROTOCOL_VERSION, LATEST_SCHEMA_VERSION)
}

#[test]
fn op_new_has_uuidv7_id_and_timestamp() {
    let op = Op::new("e1", "project", 0, json!({"name":"x"}));
    assert_eq!(op.op_id.len(), 36);
    assert_eq!(op.op_id.chars().nth(14), Some('7'));
    assert!(op.client_ts > 0);
    assert_eq!(op.base_revision, 0);
}

#[test]
fn push_ack_marks_synced_and_adopts_server_revision() {
    let p = tmp("ack");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("Demo", "/tmp/demo").unwrap();
    create_project(&conn, &proj).unwrap();
    let mut h = host();

    let report = push_pending(&conn, &mut h).unwrap();
    assert_eq!(report.synced, 1);
    assert_eq!(report.conflicts, 0);
    assert_eq!(pending_count(&conn).unwrap(), 0);
    assert_eq!(get_project(&conn, &proj.id).unwrap().unwrap().revision, 1);
    assert_eq!(h.revision_of(&proj.id), 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn idempotent_replay_does_not_double_bump_revision() {
    let mut h = host();
    let op = Op::new("e1", "project", 0, json!({"name":"x"}));
    let first = h.apply(&op).unwrap();
    let second = h.apply(&op).unwrap();
    assert_eq!(first, ApplyOutcome::Ack { new_revision: 1 });
    assert_eq!(second, ApplyOutcome::Ack { new_revision: 1 });
    assert_eq!(h.revision_of("e1"), 1);
}

#[test]
fn stale_base_records_conflict_journal_with_both_versions() {
    let p = tmp("conflict");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("Local", "/tmp/local").unwrap();
    create_project(&conn, &proj).unwrap();

    // Host already has a newer revision of the same entity.
    let mut h = host();
    h.seed(&proj.id, 5, json!({"name":"Remote"}));

    let report = push_pending(&conn, &mut h).unwrap();
    assert_eq!(report.synced, 0);
    assert_eq!(report.conflicts, 1);
    assert_eq!(conflict_count(&conn).unwrap(), 1);
    assert_eq!(pending_count(&conn).unwrap(), 0, "conflicted op leaves pending queue");

    // Both versions are kept in the journal.
    let (local, remote): (String, String) = conn
        .query_row(
            "SELECT local_payload, remote_payload FROM conflict_journal WHERE entity_id=?1",
            [&proj.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(local.contains("Local"));
    assert!(remote.contains("Remote"));
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn pull_applies_remote_changes_and_advances_cursor() {
    let pa = tmp("pullA");
    let pb = tmp("pullB");
    let ca = open_cache(&pa, &KEY).unwrap();
    let mut h = host();
    let proj = Project::new("Remote", "/tmp/r").unwrap();
    create_project(&ca, &proj).unwrap();
    push_pending(&ca, &mut h).unwrap();

    // A fresh client cache rebuilds from the host via pull.
    let cb = open_cache(&pb, &KEY).unwrap();
    assert_eq!(get_cursor(&cb).unwrap(), "");
    assert_eq!(pull_changes(&cb, &h).unwrap(), 1);
    let got = get_project(&cb, &proj.id).unwrap().unwrap();
    assert_eq!(got.name, "Remote");
    assert_eq!(got.revision, 1);
    assert_eq!(get_cursor(&cb).unwrap(), "1");
    assert_eq!(pull_changes(&cb, &h).unwrap(), 0, "cursor advanced; no new changes");
    drop(ca);
    drop(cb);
    let _ = std::fs::remove_file(&pa);
    let _ = std::fs::remove_file(&pb);
}

#[test]
fn version_negotiation_compatible_and_incompatible() {
    let h = host();
    let ok = negotiate(&h, LATEST_SCHEMA_VERSION).unwrap();
    assert!(ok.compatible);
    assert!(require_compatible(&ok).is_ok());

    let bad = negotiate(&h, LATEST_SCHEMA_VERSION + 1).unwrap();
    assert!(!bad.compatible);
    let err = require_compatible(&bad).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
}

#[test]
fn outbox_enqueue_is_durable_across_restart() {
    let p = tmp("durable");
    {
        let conn = open_cache(&p, &KEY).unwrap();
        let proj = Project::new("Pending", "/tmp/pending").unwrap();
        create_project(&conn, &proj).unwrap();
        assert_eq!(pending_count(&conn).unwrap(), 1);
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(pending_count(&conn).unwrap(), 1, "outbox must survive restart");
        let ops = sync::pending_ops(&conn).unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].entity_type, "project");
    }
    let _ = std::fs::remove_file(&p);
}