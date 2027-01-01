-- Migration 0008 — Create studio containers (Stage B).
-- One row per file-backed container (metadata + relative path). The authored
-- bytes live in the project folder as plain Markdown, CSV, or JSON; no editor
-- is part of Stage B. kind is validated by the application and by CHECK.

CREATE TABLE container (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  kind TEXT NOT NULL CHECK (kind IN ('document','slides','spreadsheet','canvas')),
  title TEXT NOT NULL,
  relative_path TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_container_project ON container(project_id);
