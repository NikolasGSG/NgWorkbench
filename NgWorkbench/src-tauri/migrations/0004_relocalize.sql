-- Migration 0004 — Relocalize to single local authoritative store (D-038 / R2b).
-- Drop the sync-only tables that are no longer used: outbox, conflict journal,
-- pull cursor, and the client-side file-backup queue (push to host removed).
-- Data continuity: the existing cache DB file becomes the sole authoritative
-- store with no conversion; per-entity `revision` columns are kept (local
-- counters, future undo). Forward-only; safe on re-run via IF EXISTS.

DROP TABLE IF EXISTS outbox;
DROP TABLE IF EXISTS conflict_journal;
DROP TABLE IF EXISTS sync_cursor;
DROP TABLE IF EXISTS file_backup_queue;
