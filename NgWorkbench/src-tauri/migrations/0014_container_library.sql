-- Migration 0014 — Create container library (E8, C15): recents and pins.
-- Additive, forward-only. (The plan table lists this as
-- 0010_container_library.sql; 0010-0013 are already taken on disk by Build
-- studio, container activity, the research upgrade, and Build AI chat.)

CREATE TABLE container_recent (
  container_id TEXT PRIMARY KEY REFERENCES container(id),
  last_opened_at INTEGER NOT NULL,
  open_count INTEGER NOT NULL DEFAULT 1,
  window_label TEXT
);

CREATE INDEX idx_container_recent_opened ON container_recent(last_opened_at DESC);

CREATE TABLE container_pin (
  container_id TEXT PRIMARY KEY REFERENCES container(id),
  pinned_at INTEGER NOT NULL
);

CREATE INDEX idx_container_pin_pinned ON container_pin(pinned_at DESC);
