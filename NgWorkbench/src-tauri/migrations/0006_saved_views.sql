-- Migration 0006 — Plan studio saved views (Stage A).
-- Custom named task views with filter criteria stored as JSON.

CREATE TABLE saved_view (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  name TEXT NOT NULL,
  filter_json TEXT NOT NULL,                -- JSON: {status?, priority?, phase_id?, sort_by?, sort_order?}
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_saved_view_project ON saved_view(project_id);