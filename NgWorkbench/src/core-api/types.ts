/// Wire types mirrored from the Rust core (serde). Keep in sync with
/// src-tauri/src/commands/mod.rs and src-tauri/src/core/{domain,sync}.rs.
export interface AppInfo {
  name: string;
  version: string;
  schema_version: number;
}

export type TaskStatus = 'todo' | 'in_progress' | 'done' | 'cancelled';
export type Priority = 'low' | 'medium' | 'high' | 'urgent';

export interface Project {
  id: string;
  name: string;
  root_path: string;
  description: string;
  position: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface Task {
  id: string;
  project_id: string;
  parent_task_id: string | null;
  title: string;
  status: TaskStatus;
  priority: Priority;
  estimate_minutes: number | null;
  position: number;
  start_date: number | null;
  due_date: number | null;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface Milestone {
  id: string;
  project_id: string;
  phase_id: string | null;
  name: string;
  due_date: number | null;
  position: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface Phase {
  id: string;
  project_id: string;
  name: string;
  position: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface TaskDependency {
  id: string;
  task_id: string;
  depends_on_task_id: string;
  kind: string;
  created_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface TimeEntry {
  id: string;
  project_id: string;
  task_id: string | null;
  start_ts: number;
  end_ts: number | null;
  comment: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface Decision {
  id: string;
  project_id: string;
  title: string;
  body: string;
  decided_at: number | null;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export type RuleTriggerKind = 'task_created' | 'status_changed' | 'status_gate' | 'manual';
export type RuleApprovalMode = 'automatic' | 'manual';
export type GateCheck = 'estimate_set' | 'dependencies_done';
export type RuleActionKind =
  | 'set_status'
  | 'set_priority'
  | 'set_estimate'
  | 'set_due_in_days';
export type RuleProposalStatus = 'pending' | 'approved' | 'rejected';

export interface Rule {
  id: string;
  project_id: string;
  name: string;
  trigger_kind: RuleTriggerKind;
  trigger_from_status: TaskStatus | null;
  trigger_to_status: TaskStatus | null;
  condition_priority: Priority | null;
  condition_status: TaskStatus | null;
  gate_check: GateCheck | null;
  approval_mode: RuleApprovalMode;
  enabled: boolean;
  position: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface RuleAction {
  id: string;
  rule_id: string;
  kind: RuleActionKind;
  value: string;
  position: number;
  created_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface RuleWithActions {
  rule: Rule;
  actions: RuleAction[];
}

export interface RuleActionInput {
  kind: RuleActionKind;
  value: string;
}

export interface RuleProposal {
  id: string;
  project_id: string;
  rule_id: string;
  task_id: string;
  action_kind: RuleActionKind;
  value: string;
  status: RuleProposalStatus;
  created_at: number;
  resolved_at: number | null;
  revision: number;
}

export interface RuleRun {
  id: string;
  project_id: string;
  rule_id: string;
  task_id: string | null;
  trigger_kind: RuleTriggerKind;
  outcome: string;
  message: string;
  created_at: number;
}

export interface RulePreviewChange {
  kind: RuleActionKind;
  value: string;
  current_value: string;
  noop: boolean;
}

export interface RulePreviewItem {
  task_id: string;
  task_title: string;
  changes: RulePreviewChange[];
}

export interface RulePreview {
  rule_id: string;
  items: RulePreviewItem[];
}

export interface RuleRunReport {
  rule_id: string;
  matched: number;
  changed: number;
}

export interface Note {
  id: string;
  project_id: string;
  title: string;
  relative_path: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface ArtifactLink {
  id: string;
  source_id: string;
  source_type: string;
  target_id: string;
  target_type: string;
  relation: string;
  created_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface FileRef {
  id: string;
  project_id: string;
  relative_path: string;
  name: string;
  size_bytes: number | null;
  mtime: number | null;
  content_hash: string | null;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface RescanReport {
  added: string[];
  changed: string[];
  missing: string[];
  unchanged: number;
}

export interface SearchHit {
  entity_type: string;
  entity_id: string;
  title: string;
  snippet: string;
  rank: number;
}

export interface PortInfo {
  id: string;
  display_name: string;
  status: string;
  permission_scope: string;
  capabilities: string[];
  last_error: string | null;
}

export interface BackupInfo {
  schema_version: number;
  integrity_ok: boolean;
  project_count: number;
  task_count: number;
  note_count: number;
}

export interface SavedView {
  id: string;
  project_id: string;
  name: string;
  filter_json: string;
  position: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface SavedViewFilter {
  status?: TaskStatus;
  priority?: Priority;
  phase_id?: string;
  sort_by?: 'due_date' | 'priority' | 'created_at' | 'title';
  sort_order?: 'asc' | 'desc';
}

export interface ScheduledTask {
  task_id: string;
  title: string;
  status: TaskStatus;
  duration_ms: number;
  earliest_start: number;
  earliest_finish: number;
  latest_start: number;
  latest_finish: number;
  float_ms: number;
  is_critical: boolean;
}

export interface CriticalPathResult {
  tasks: ScheduledTask[];
  critical_path_ids: string[];
  total_duration_ms: number;
  has_cycle: boolean;
}

export interface ImpactedTask {
  task_id: string;
  title: string;
  original_due_date: number | null;
  shifted_due_date: number | null;
  shift_ms: number;
  depth: number;
}

export interface ScheduleImpactResult {
  source_task_id: string;
  shift_ms: number;
  impacted_tasks: ImpactedTask[];
}