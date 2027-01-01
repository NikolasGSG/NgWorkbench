-- Migration 0016 — Operate studio (Stage E, slice O1): contacts, meetings
-- (participants/agenda/actions), communication log, follow-ups, review
-- packets, local time blocks, structured dataset metadata (files stay CSV
-- containers), local forms, metric definitions, analysis records, and local
-- automation run history. Additive, forward-only. (Next free number on disk
-- 2026-12-31: 0001–0015 existed before this migration.)

CREATE TABLE contact (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  name TEXT NOT NULL,
  organization TEXT NOT NULL DEFAULT '',
  role TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_contact_project ON contact(project_id);

CREATE TABLE meeting (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  title TEXT NOT NULL,
  starts_at INTEGER NOT NULL,
  duration_minutes INTEGER NOT NULL DEFAULT 60,
  location TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'planned'
    CHECK (status IN ('planned','held','cancelled')),
  minutes_note_id TEXT REFERENCES note(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_project ON meeting(project_id, starts_at);

CREATE TABLE meeting_participant (
  id TEXT PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meeting(id),
  contact_id TEXT REFERENCES contact(id),
  name TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT 'attendee'
    CHECK (role IN ('organizer','attendee')),
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_participant_meeting ON meeting_participant(meeting_id);

CREATE TABLE meeting_agenda_item (
  id TEXT PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meeting(id),
  text TEXT NOT NULL,
  entity_type TEXT,
  entity_id TEXT,
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_agenda_meeting ON meeting_agenda_item(meeting_id);

CREATE TABLE meeting_action (
  id TEXT PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meeting(id),
  task_id TEXT NOT NULL REFERENCES task(id),
  owner_contact_id TEXT REFERENCES contact(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_action_meeting ON meeting_action(meeting_id);

CREATE TABLE communication_log (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  contact_id TEXT REFERENCES contact(id),
  meeting_id TEXT REFERENCES meeting(id),
  kind TEXT NOT NULL DEFAULT 'other'
    CHECK (kind IN ('email','call','message','meeting','other')),
  occurred_at INTEGER NOT NULL,
  summary TEXT NOT NULL,
  link_uri TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_comm_log_project ON communication_log(project_id, occurred_at);

CREATE TABLE follow_up (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  contact_id TEXT REFERENCES contact(id),
  meeting_id TEXT REFERENCES meeting(id),
  title TEXT NOT NULL,
  due_at INTEGER,
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_follow_up_project ON follow_up(project_id, status);

CREATE TABLE review_packet (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  meeting_id TEXT REFERENCES meeting(id),
  title TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_review_packet_project ON review_packet(project_id);

CREATE TABLE review_packet_item (
  id TEXT PRIMARY KEY,
  packet_id TEXT NOT NULL REFERENCES review_packet(id),
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  label TEXT NOT NULL DEFAULT '',
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_review_packet_item_packet ON review_packet_item(packet_id);

CREATE TABLE time_block (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  title TEXT NOT NULL,
  start_ts INTEGER NOT NULL,
  end_ts INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_time_block_project ON time_block(project_id, start_ts);

CREATE TABLE dataset (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  container_id TEXT NOT NULL UNIQUE REFERENCES container(id),
  description TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_dataset_project ON dataset(project_id);

CREATE TABLE dataset_field (
  id TEXT PRIMARY KEY,
  dataset_id TEXT NOT NULL REFERENCES dataset(id),
  name TEXT NOT NULL,
  field_type TEXT NOT NULL DEFAULT 'text'
    CHECK (field_type IN ('text','number','date','boolean','choice')),
  required INTEGER NOT NULL DEFAULT 0,
  unique_value INTEGER NOT NULL DEFAULT 0,
  choices_json TEXT NOT NULL DEFAULT '[]',
  min_value REAL,
  max_value REAL,
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_dataset_field_dataset ON dataset_field(dataset_id);

CREATE TABLE dataset_form (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  dataset_id TEXT NOT NULL REFERENCES dataset(id),
  title TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  field_ids_json TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_dataset_form_project ON dataset_form(project_id);

CREATE TABLE metric_definition (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  name TEXT NOT NULL,
  definition TEXT NOT NULL DEFAULT '',
  calculation TEXT NOT NULL DEFAULT '',
  source_dataset_id TEXT REFERENCES dataset(id),
  source_field TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_metric_definition_project ON metric_definition(project_id);

CREATE TABLE analysis_record (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  dataset_id TEXT REFERENCES dataset(id),
  title TEXT NOT NULL,
  method TEXT NOT NULL DEFAULT '',
  source_version TEXT NOT NULL DEFAULT '',
  output_entity_type TEXT NOT NULL DEFAULT '',
  output_entity_id TEXT NOT NULL DEFAULT '',
  output_path TEXT NOT NULL DEFAULT '',
  app_version TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_analysis_record_project ON analysis_record(project_id, created_at);

CREATE TABLE automation_run (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  kind TEXT NOT NULL CHECK (kind IN ('rollover','file_move')),
  summary TEXT NOT NULL,
  changes_json TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  undone_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_automation_run_project ON automation_run(project_id, created_at);
