-- Migration 0010 — Build studio (Stage D).
-- Repository links, dev commands + runs, commit-to-task links, issues,
-- releases, snippets, and environment notes. Numbered 0010 because the
-- Research studio claimed 0009 first in the parallel session (the Create
-- editors plan renumbers its planned 0009-0012 after both).
-- Authored code stays in the user's own Git repositories, untouched; these
-- tables hold only NgWorkbench metadata (ids, paths, labels, records).

CREATE TABLE build_repo (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  name TEXT NOT NULL,
  path TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE dev_command (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  repo_id TEXT NOT NULL REFERENCES build_repo(id),
  name TEXT NOT NULL,
  command TEXT NOT NULL,
  working_dir TEXT NOT NULL DEFAULT '',
  timeout_seconds INTEGER NOT NULL DEFAULT 120,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE dev_command_run (
  id TEXT PRIMARY KEY,
  command_id TEXT NOT NULL REFERENCES dev_command(id),
  started_at INTEGER NOT NULL,
  finished_at INTEGER NOT NULL,
  exit_code INTEGER,
  timed_out INTEGER NOT NULL DEFAULT 0,
  truncated INTEGER NOT NULL DEFAULT 0,
  output TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE commit_link (
  id TEXT PRIMARY KEY,
  repo_id TEXT NOT NULL REFERENCES build_repo(id),
  task_id TEXT NOT NULL REFERENCES task(id),
  commit_hash TEXT NOT NULL,
  subject TEXT NOT NULL DEFAULT '',
  matched_by TEXT NOT NULL CHECK (matched_by IN ('manual','task_id_in_subject','title_in_subject')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE build_issue (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  repo_id TEXT REFERENCES build_repo(id),
  task_id TEXT REFERENCES task(id),
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  severity TEXT NOT NULL CHECK (severity IN ('low','medium','high','critical')),
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','in_progress','resolved','closed')),
  environment TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE build_release (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  repo_id TEXT REFERENCES build_repo(id),
  version TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned','released','archived')),
  notes TEXT NOT NULL DEFAULT '',
  known_issues TEXT NOT NULL DEFAULT '',
  checks_json TEXT NOT NULL DEFAULT '[]',
  released_at INTEGER,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE build_snippet (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  repo_id TEXT REFERENCES build_repo(id),
  title TEXT NOT NULL,
  language TEXT NOT NULL DEFAULT '',
  code TEXT NOT NULL,
  source_ref TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE build_env_note (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  repo_id TEXT REFERENCES build_repo(id),
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_build_repo_project ON build_repo(project_id);
CREATE INDEX idx_dev_command_project ON dev_command(project_id);
CREATE INDEX idx_dev_command_repo ON dev_command(repo_id);
CREATE INDEX idx_dev_run_command ON dev_command_run(command_id);
CREATE INDEX idx_commit_link_repo ON commit_link(repo_id);
CREATE INDEX idx_commit_link_task ON commit_link(task_id);
CREATE INDEX idx_build_issue_project ON build_issue(project_id);
CREATE INDEX idx_build_release_project ON build_release(project_id);
CREATE INDEX idx_build_snippet_project ON build_snippet(project_id);
CREATE INDEX idx_build_env_note_project ON build_env_note(project_id);
