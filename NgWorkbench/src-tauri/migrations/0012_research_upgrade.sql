-- Migration 0012 — Research studio upgrade (Tiers A-C): pins, recents,
-- saved research views, and the note-body FTS index cache.
-- Additive, forward-only. (Number assigned as next free on disk 2026-12-31:
-- 0010 Build studio, 0011 Create container activity landed first.)

CREATE TABLE research_pin (
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  pinned_at INTEGER NOT NULL,
  PRIMARY KEY(entity_type, entity_id)
);

CREATE TABLE research_recent (
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  last_opened_at INTEGER NOT NULL,
  open_count INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY(entity_type, entity_id)
);

CREATE TABLE research_saved_view (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  kind TEXT NOT NULL CHECK (kind IN ('notes','sources')),
  name TEXT NOT NULL,
  filter_json TEXT NOT NULL,
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_research_saved_view_project ON research_saved_view(project_id, kind);

CREATE TABLE research_search_meta (
  note_id TEXT PRIMARY KEY REFERENCES note(id),
  mtime INTEGER NOT NULL,
  size_bytes INTEGER NOT NULL,
  indexed_at INTEGER NOT NULL
);

CREATE VIRTUAL TABLE research_search_fts USING fts5(
  note_id UNINDEXED,
  title,
  body
);
