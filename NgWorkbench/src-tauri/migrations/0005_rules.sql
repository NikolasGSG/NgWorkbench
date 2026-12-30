-- Migration 0005 — Plan studio rules/automation engine (Stage A).
-- Additive, forward-only: rules (action rules and status gates), their ordered
-- actions, pending approval proposals for manual-approval rules, and an
-- append-only run history.

CREATE TABLE rule (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  name TEXT NOT NULL,
  trigger_kind TEXT NOT NULL,               -- task_created | status_changed | status_gate | manual
  trigger_from_status TEXT,                 -- status_changed / status_gate only
  trigger_to_status TEXT,                   -- status_changed / status_gate only
  condition_priority TEXT,                  -- optional task filter
  condition_status TEXT,                    -- optional task filter (manual rules)
  gate_check TEXT,                          -- status_gate only: estimate_set | dependencies_done
  approval_mode TEXT NOT NULL DEFAULT 'automatic', -- automatic | manual
  enabled INTEGER NOT NULL DEFAULT 1,
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_rule_project ON rule(project_id);

CREATE TABLE rule_action (
  id TEXT PRIMARY KEY,
  rule_id TEXT NOT NULL REFERENCES rule(id),
  kind TEXT NOT NULL,                       -- set_status | set_priority | set_estimate | set_due_in_days
  value TEXT NOT NULL,
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_rule_action_rule ON rule_action(rule_id);

CREATE TABLE rule_proposal (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  rule_id TEXT NOT NULL REFERENCES rule(id),
  task_id TEXT NOT NULL REFERENCES task(id),
  action_kind TEXT NOT NULL,
  value TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending',   -- pending | approved | rejected
  created_at INTEGER NOT NULL,
  resolved_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_rule_proposal_project ON rule_proposal(project_id, status);

CREATE TABLE rule_run (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  rule_id TEXT NOT NULL REFERENCES rule(id),
  task_id TEXT REFERENCES task(id),
  trigger_kind TEXT NOT NULL,
  outcome TEXT NOT NULL,                    -- applied | proposed | conflict | approved | rejected
  message TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL
);

CREATE INDEX idx_rule_run_project ON rule_run(project_id, created_at);
