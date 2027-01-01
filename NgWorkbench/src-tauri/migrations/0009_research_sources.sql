-- Migration 0009 — Research studio source library.
-- Bibliographic metadata only; excerpts/reading notes live in the linked
-- Markdown note file (reading_note_id -> note), never only in this row.
-- Additive, forward-only. (Number assigned as next free on disk 2026-12-30;
-- the Create editors plan renumbers its planned 0009-0012 when it builds.)

CREATE TABLE research_source (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  title TEXT NOT NULL,
  authors TEXT NOT NULL DEFAULT '',
  year INTEGER,
  source_type TEXT NOT NULL DEFAULT 'other'
    CHECK (source_type IN ('web','book','paper','article','video','other')),
  url TEXT NOT NULL DEFAULT '',
  doi TEXT NOT NULL DEFAULT '',
  publisher TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'to_read'
    CHECK (status IN ('to_read','reading','read')),
  reading_note_id TEXT REFERENCES note(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_research_source_project ON research_source(project_id);
