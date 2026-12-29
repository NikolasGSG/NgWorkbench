-- Migration 0002 — settings key/value (P-07) + per-window session (D-014).
-- Additive, forward-only.

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE window_session (
  label TEXT PRIMARY KEY,
  active_project_id TEXT,
  state TEXT NOT NULL DEFAULT '{}',
  updated_at INTEGER NOT NULL
);