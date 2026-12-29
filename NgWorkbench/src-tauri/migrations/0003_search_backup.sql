-- Migration 0003 — Phase 5: FTS5 search index (D-034/O-08) and the durable
-- client-side file-backup queue (D-018; push to host arrives at S3/S4).
-- Additive, forward-only.

CREATE VIRTUAL TABLE search_index USING fts5(
  entity_type UNINDEXED,
  entity_id UNINDEXED,
  title,
  body
);

CREATE TABLE file_backup_queue (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  relative_path TEXT NOT NULL,
  size_bytes INTEGER NOT NULL,
  mtime INTEGER NOT NULL,
  state TEXT NOT NULL DEFAULT 'pending',
  queued_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE(project_id, relative_path)
);

CREATE INDEX idx_file_backup_queue_project ON file_backup_queue(project_id, state);
