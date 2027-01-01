-- Migration 0015 — Create container search (E9, C14): FTS5 index over container
-- text plus mtime/size metadata for refresh. Additive, forward-only. (The plan
-- table lists this as 0011_container_search.sql; 0011-0014 are already taken on
-- disk by container activity, the research upgrade, Build AI chat, and the
-- container library.)

CREATE TABLE container_search_meta (
  container_id TEXT PRIMARY KEY REFERENCES container(id),
  mtime INTEGER NOT NULL,
  size_bytes INTEGER NOT NULL,
  indexed_at INTEGER NOT NULL
);

CREATE VIRTUAL TABLE container_search_fts USING fts5(
  container_id UNINDEXED,
  title,
  body
);
