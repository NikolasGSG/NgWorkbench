-- Migration 0011 — Container editor activity log (Editors upgrade E3).
-- Renumbered from the plan's 0009: the Research studio claimed 0009 and the
-- Build studio claimed 0010 in parallel sessions (the Create editors plan
-- renumbers its remaining migrations the same way). Additive and
-- forward-only. One row per editor activity for a container; rows are capped
-- at 500 per container by the repository (oldest pruned on insert).

CREATE TABLE container_activity (
  id TEXT PRIMARY KEY,
  container_id TEXT NOT NULL REFERENCES container(id),
  project_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  actor TEXT NOT NULL CHECK (actor IN ('app','external','system')),
  detail TEXT NOT NULL DEFAULT '',
  version_id TEXT,
  window_label TEXT,
  created_at INTEGER NOT NULL
);

CREATE INDEX idx_container_activity_container ON container_activity(container_id, created_at DESC);
