//! Sync contracts (D-018 / ARCHITECTURE §19): op format, durable outbox,
//! idempotent apply, base-revision conflict check, conflict journal (both
//! versions kept for owner review), pull cursor, version negotiation. `HostApi`
//! is the network boundary; `MockHost` stands in for the authoritative host
//! until S3 — no network calls are made in this milestone.

use std::collections::HashMap;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::domain::{new_id, now_ms};
use crate::core::repositories;
use crate::error::{AppResult, ErrorKind, AppError};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Op {
    pub op_id: String,
    pub entity_id: String,
    pub entity_type: String,
    pub base_revision: i64,
    pub payload: Value,
    pub client_ts: i64,
}

impl Op {
    pub fn new(entity_id: &str, entity_type: &str, base_revision: i64, payload: Value) -> Self {
        Self {
            op_id: new_id(),
            entity_id: entity_id.to_string(),
            entity_type: entity_type.to_string(),
            base_revision,
            payload,
            client_ts: now_ms(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ApplyOutcome {
    Ack { new_revision: i64 },
    Conflict { remote_revision: i64, remote_payload: Value },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Handshake {
    pub protocol_version: u32,
    pub schema_version: u32,
    pub compatible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub entity_id: String,
    pub entity_type: String,
    pub revision: i64,
    pub payload: Value,
    pub cursor: String,
}

/// The authoritative-host boundary. The real implementation is the axum API
/// client (S3); tests use MockHost. No network exists in this milestone.
pub trait HostApi {
    fn handshake(&self, client_protocol: u32, client_schema: u32) -> AppResult<Handshake>;
    fn apply(&mut self, op: &Op) -> AppResult<ApplyOutcome>;
    fn pull(&self, cursor: &str) -> AppResult<Vec<Change>>;
}

/// In-memory authoritative host for tests. Enforces base-revision checks,
/// atomic apply + revision bump, and idempotent op-id replay.
pub struct MockHost {
    pub protocol_version: u32,
    pub schema_version: u32,
    entities: HashMap<String, (i64, Value)>,
    applied: HashMap<String, i64>,
    changes: Vec<Change>,
}

impl MockHost {
    pub fn new(protocol_version: u32, schema_version: u32) -> Self {
        Self {
            protocol_version,
            schema_version,
            entities: HashMap::new(),
            applied: HashMap::new(),
            changes: Vec::new(),
        }
    }
    pub fn seed(&mut self, entity_id: &str, revision: i64, payload: Value) {
        self.entities.insert(entity_id.to_string(), (revision, payload));
    }
    pub fn revision_of(&self, entity_id: &str) -> i64 {
        self.entities.get(entity_id).map(|(r, _)| *r).unwrap_or(0)
    }
}

impl HostApi for MockHost {
    fn handshake(&self, client_protocol: u32, client_schema: u32) -> AppResult<Handshake> {
        Ok(Handshake {
            protocol_version: self.protocol_version,
            schema_version: self.schema_version,
            compatible: client_protocol == self.protocol_version
                && client_schema == self.schema_version,
        })
    }
    fn apply(&mut self, op: &Op) -> AppResult<ApplyOutcome> {
        if let Some(&rev) = self.applied.get(&op.op_id) {
            return Ok(ApplyOutcome::Ack { new_revision: rev });
        }
        let current = self.revision_of(&op.entity_id);
        if current != op.base_revision {
            let remote_payload = self
                .entities
                .get(&op.entity_id)
                .map(|(_, p)| p.clone())
                .unwrap_or(Value::Null);
            return Ok(ApplyOutcome::Conflict {
                remote_revision: current,
                remote_payload,
            });
        }
        let new_revision = current + 1;
        self.entities
            .insert(op.entity_id.clone(), (new_revision, op.payload.clone()));
        self.applied.insert(op.op_id.clone(), new_revision);
        let cursor = (self.changes.len() + 1).to_string();
        self.changes.push(Change {
            entity_id: op.entity_id.clone(),
            entity_type: op.entity_type.clone(),
            revision: new_revision,
            payload: op.payload.clone(),
            cursor,
        });
        Ok(ApplyOutcome::Ack { new_revision })
    }
    fn pull(&self, cursor: &str) -> AppResult<Vec<Change>> {
        let start: usize = cursor.parse().unwrap_or(0);
        Ok(self
            .changes
            .iter()
            .filter(|c| c.cursor.parse::<usize>().unwrap_or(0) > start)
            .cloned()
            .collect())
    }
}

// ---------- Durable outbox ----------

pub fn enqueue(conn: &Connection, op: &Op) -> AppResult<()> {
    conn.execute(
        "INSERT INTO outbox(op_id,entity_id,entity_type,base_revision,payload,client_ts,state,created_at)
         VALUES(?1,?2,?3,?4,?5,?6,'pending',?7)",
        params![
            op.op_id, op.entity_id, op.entity_type, op.base_revision,
            op.payload.to_string(), op.client_ts, op.client_ts
        ],
    )?;
    Ok(())
}

pub fn pending_ops(conn: &Connection) -> AppResult<Vec<Op>> {
    let mut stmt = conn.prepare(
        "SELECT op_id,entity_id,entity_type,base_revision,payload,client_ts
         FROM outbox WHERE state='pending' ORDER BY created_at, op_id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
        ))
    })?;
    let mut ops = Vec::new();
    for row in rows {
        let (op_id, entity_id, entity_type, base_revision, payload, client_ts) = row?;
        ops.push(Op {
            op_id,
            entity_id,
            entity_type,
            base_revision,
            payload: serde_json::from_str(&payload)?,
            client_ts,
        });
    }
    Ok(ops)
}

pub fn pending_count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("SELECT count(*) FROM outbox WHERE state='pending'", [], |r| {
        r.get(0)
    })?)
}

pub fn mark_synced(conn: &Connection, op_id: &str) -> AppResult<()> {
    conn.execute("UPDATE outbox SET state='synced' WHERE op_id=?1", [op_id])?;
    Ok(())
}

pub fn mark_conflict(conn: &Connection, op_id: &str) -> AppResult<()> {
    conn.execute("UPDATE outbox SET state='conflict' WHERE op_id=?1", [op_id])?;
    Ok(())
}

// ---------- Conflict journal (both versions kept) ----------

pub fn record_conflict(
    conn: &Connection,
    op: &Op,
    remote_revision: i64,
    remote_payload: &Value,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO conflict_journal(id,op_id,entity_id,entity_type,local_payload,remote_payload,base_revision,remote_revision,created_at,resolved_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,NULL)",
        params![
            new_id(), op.op_id, op.entity_id, op.entity_type,
            op.payload.to_string(), remote_payload.to_string(),
            op.base_revision, remote_revision, now_ms()
        ],
    )?;
    Ok(())
}

pub fn conflict_count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM conflict_journal WHERE resolved_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

#[derive(Debug, Clone, Serialize)]
pub struct ConflictRecord {
    pub id: String,
    pub op_id: String,
    pub entity_id: String,
    pub entity_type: String,
    pub local_payload: Value,
    pub remote_payload: Value,
    pub base_revision: i64,
    pub remote_revision: i64,
    pub created_at: i64,
}

/// Unresolved conflict-journal rows, oldest first, for owner review.
pub fn list_conflicts(conn: &Connection) -> AppResult<Vec<ConflictRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id,op_id,entity_id,entity_type,local_payload,remote_payload,base_revision,remote_revision,created_at
         FROM conflict_journal WHERE resolved_at IS NULL ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
            r.get::<_, i64>(8)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, op_id, entity_id, entity_type, local, remote, base, remote_rev, created) = row?;
        out.push(ConflictRecord {
            id,
            op_id,
            entity_id,
            entity_type,
            local_payload: serde_json::from_str(&local)?,
            remote_payload: serde_json::from_str(&remote)?,
            base_revision: base,
            remote_revision: remote_rev,
            created_at: created,
        });
    }
    Ok(out)
}

// ---------- Pull cursor ----------

pub fn get_cursor(conn: &Connection) -> AppResult<String> {
    Ok(conn.query_row("SELECT cursor FROM sync_cursor WHERE id=1", [], |r| r.get(0))?)
}

pub fn set_cursor(conn: &Connection, cursor: &str, ts: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE sync_cursor SET cursor=?1, last_synced_at=?2 WHERE id=1",
        params![cursor, ts],
    )?;
    Ok(())
}

// ---------- Orchestration ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PushReport {
    pub synced: usize,
    pub conflicts: usize,
}

/// Push pending ops in order; ack → mark synced + adopt server revision;
/// stale base → journal both versions + mark conflict (never silent loss).
pub fn push_pending(conn: &Connection, host: &mut dyn HostApi) -> AppResult<PushReport> {
    let ops = pending_ops(conn)?;
    let mut synced = 0;
    let mut conflicts = 0;
    for op in ops {
        match host.apply(&op)? {
            ApplyOutcome::Ack { new_revision } => {
                mark_synced(conn, &op.op_id)?;
                repositories::set_revision(conn, &op.entity_type, &op.entity_id, new_revision)?;
                synced += 1;
            }
            ApplyOutcome::Conflict { remote_revision, remote_payload } => {
                record_conflict(conn, &op, remote_revision, &remote_payload)?;
                mark_conflict(conn, &op.op_id)?;
                conflicts += 1;
            }
        }
    }
    Ok(PushReport { synced, conflicts })
}

/// Pull remote changes since the cursor, apply to cache, advance the cursor.
pub fn pull_changes(conn: &Connection, host: &dyn HostApi) -> AppResult<usize> {
    let cursor = get_cursor(conn)?;
    let changes = host.pull(&cursor)?;
    let mut last = cursor;
    let mut applied = 0;
    for ch in changes {
        repositories::apply_remote(conn, &ch.entity_type, &ch.payload, ch.revision)?;
        last = ch.cursor;
        applied += 1;
    }
    if applied > 0 {
        set_cursor(conn, &last, now_ms())?;
    }
    Ok(applied)
}

/// Version negotiation: incompatible → explicit upgrade-required, never silent
/// mutation. Returns the handshake; the caller decides how to surface it.
pub fn negotiate(host: &dyn HostApi, client_schema: u32) -> AppResult<Handshake> {
    host.handshake(PROTOCOL_VERSION, client_schema)
}

/// Convenience: an incompatible handshake is an explicit error state.
pub fn require_compatible(h: &Handshake) -> AppResult<()> {
    if h.compatible {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorKind::Conflict,
            "upgrade required: client/server protocol or schema version incompatible",
        ))
    }
}