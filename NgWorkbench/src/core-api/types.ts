/// Wire types mirrored from the Rust core (serde). Keep in sync with
/// src-tauri/src/commands/mod.rs and the DTO structs in src-tauri/src/core/.
export interface AppInfo {
  name: string;
  version: string;
  schema_version: number;
}

export type TaskStatus = 'todo' | 'in_progress' | 'done' | 'cancelled';
export type Priority = 'low' | 'medium' | 'high' | 'urgent';
export type RecurrenceFreq = 'daily' | 'weekly' | 'monthly';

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
  recurrence_freq: RecurrenceFreq | null;
  recurrence_interval: number;
  recurrence_until: number | null;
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

export interface TaskTimeRow {
  task_id: string;
  title: string;
  status: TaskStatus;
  estimate_minutes: number | null;
  actual_minutes: number;
  variance_minutes: number | null;
  entry_count: number;
}

export interface WeeklySummary {
  year: number;
  week: number;
  total_minutes: number;
  entry_count: number;
}

export interface TimeReport {
  task_rows: TaskTimeRow[];
  weekly_summaries: WeeklySummary[];
  total_estimate_minutes: number | null;
  total_actual_minutes: number;
  total_variance_minutes: number | null;
  unassigned_minutes: number;
}

export type HealthFlag = 'late' | 'blocked' | 'stalled' | 'inactive';
export type HealthStatus =
  | 'on_track'
  | 'complete'
  | 'stalled'
  | 'inactive'
  | 'late'
  | 'blocked';

export interface ProjectHealth {
  project_id: string;
  status: HealthStatus;
  flags: HealthFlag[];
  open_tasks: number;
  done_tasks: number;
  cancelled_tasks: number;
  overdue_tasks: number;
  blocked_tasks: number;
  last_activity_ms: number | null;
  days_since_activity: number | null;
  stalled_days: number;
  inactive_days: number;
}

export type ContainerKind = 'document' | 'slides' | 'spreadsheet' | 'canvas';

export interface ContainerInfo {
  id: string;
  project_id: string;
  kind: ContainerKind;
  title: string;
  relative_path: string;
  exists: boolean;
  size_bytes: number | null;
  mtime: number | null;
  created_at: number;
  updated_at: number;
  revision: number;
}

export interface TemplateItem {
  kind: ContainerKind;
  title: string;
}

export interface ContainerTemplate {
  id: string;
  name: string;
  description: string;
  items: TemplateItem[];
}

export interface ContainerContent {
  id: string;
  project_id: string;
  kind: ContainerKind;
  title: string;
  relative_path: string;
  content: string;
  size_bytes: number;
  mtime: number;
  revision: number;
}

export type ConflictReason = 'changed' | 'missing' | 'unreadable' | 'too_large';

export interface ContainerDiskState {
  exists: boolean;
  mtime: number | null;
  sizeBytes: number | null;
  content: string | null;
  readError: string | null;
}

export interface ContainerConflict {
  reason: ConflictReason;
  expectedMtime: number | null;
  expectedSize: number | null;
  disk: ContainerDiskState;
}

export type SaveOutcome =
  | { status: 'saved'; content: ContainerContent; notice?: string }
  | { status: 'conflict'; conflict: ContainerConflict };

export type ContainerVersionSource = 'save' | 'restore' | 'duplicate';

export interface ContainerVersionInfo {
  id: string;
  savedAt: number;
  revision: number;
  source: ContainerVersionSource;
  sizeBytes: number;
  error: string | null;
}

export interface ContainerVersionList {
  versions: ContainerVersionInfo[];
  limit: number;
  maxBytes: number;
}

export type ContainerActivityActor = 'app' | 'external' | 'system';

export interface ContainerActivity {
  id: string;
  containerId: string;
  projectId: string;
  kind: string;
  actor: ContainerActivityActor;
  detail: string;
  versionId: string | null;
  windowLabel: string | null;
  createdAt: number;
}

// ---------- Create studio container actions (E7) ----------

export interface TrashOutcome {
  containerId: string;
  trashPath: string | null;
  leftoverSourcePath: string | null;
  notice: string | null;
}

export interface RestoreOutcome {
  container: ContainerInfo;
  fileMissing: boolean;
  notice: string | null;
}

export interface MoveOutcome {
  container: ContainerInfo;
  leftoverSourcePath: string | null;
  notice: string | null;
}

export interface ContainerLibraryEntry {
  container: ContainerInfo;
  pinned: boolean;
  pinnedAt: number | null;
  lastOpenedAt: number | null;
  openCount: number;
}

export interface ContainerLibrary {
  entries: ContainerLibraryEntry[];
}

export interface ContainerSearchHit {
  containerId: string;
  projectId: string;
  projectName: string;
  title: string;
  kind: ContainerKind;
  relativePath: string;
  snippet: string;
  matchCount: number;
  matchIndexes: number[];
}

export interface ContainerSearchResult {
  query: string;
  hits: ContainerSearchHit[];
  skippedCount: number;
}

export interface ContainerSearchRefresh {
  indexed: number;
  skippedCount: number;
}

export interface TrashedContainerInfo {
  id: string;
  projectId: string;
  projectName: string;
  kind: ContainerKind;
  title: string;
  originalRelativePath: string | null;
  fileName: string | null;
  trashedAt: number | null;
  deletedAt: number;
  legacy: boolean;
  bytesAvailable: boolean;
  canRestore: boolean;
  reason: string | null;
}

// ---------- Research studio (Stage C) ----------

export interface NoteInfo {
  id: string;
  project_id: string;
  title: string;
  relative_path: string;
  exists: boolean;
  size_bytes: number | null;
  mtime: number | null;
  created_at: number;
  updated_at: number;
  revision: number;
  tags: Tag[];
}

export interface NoteContent {
  id: string;
  project_id: string;
  title: string;
  relative_path: string;
  content: string;
  size_bytes: number;
  mtime: number;
  revision: number;
}

export interface NoteTemplate {
  id: string;
  label: string;
  description: string;
}

export interface Tag {
  id: string;
  name: string;
  created_at: number;
  deleted_at: number | null;
  revision: number;
}

export type SourceType = 'web' | 'book' | 'paper' | 'article' | 'video' | 'other';
export type SourceStatus = 'to_read' | 'reading' | 'read';

export interface ResearchSource {
  id: string;
  project_id: string;
  title: string;
  authors: string;
  year: number | null;
  source_type: SourceType;
  url: string;
  doi: string;
  publisher: string;
  status: SourceStatus;
  reading_note_id: string | null;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface DuplicatePathGroup {
  relative_path: string;
  notes: NoteInfo[];
}

export interface ResearchChecks {
  broken_links: ArtifactLink[];
  missing_files: NoteInfo[];
  duplicate_paths: DuplicatePathGroup[];
  sources_missing_details: ResearchSource[];
  unlinked_decisions: Decision[];
  orphan_notes: NoteInfo[];
}

export interface ResearchSearchHit {
  entity_type: string;
  entity_id: string;
  title: string;
  snippet: string;
  line: number | null;
}

export interface ResearchSearchResult {
  hits: ResearchSearchHit[];
  skipped_files: number;
}

export interface NoteDraft {
  note_id: string;
  window_label: string;
  content: string;
  base_mtime: number | null;
  base_size: number | null;
  saved_at: number;
}

export interface NoteVersionInfo {
  id: string;
  created_at: number;
  revision: number;
  size_bytes: number;
}

export interface ResearchRef {
  entity_type: string;
  entity_id: string;
  title: string;
  at: number;
  open_count: number;
}

export interface ResearchSavedView {
  id: string;
  project_id: string;
  kind: string;
  name: string;
  filter_json: string;
  position: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface DeletedResearch {
  notes: Note[];
  sources: ResearchSource[];
}

export interface BibImportReport {
  created: number;
  skipped_duplicates: number;
  errors: string[];
}

export interface FolderImportReport {
  imported: number;
  skipped_existing: number;
  skipped_invalid: number;
  paths: string[];
}

export interface ContainerDraft {
  version: number;
  containerId: string;
  projectId: string;
  kind: ContainerKind;
  relativePath: string;
  windowLabel: string;
  baseMtime: number | null;
  baseSize: number | null;
  savedAt: number;
  content: string;
  stale: boolean;
}

// ---------- Build studio (Stage D) ----------

export interface BuildRepo {
  id: string;
  project_id: string;
  name: string;
  path: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export type GitFileCategory =
  | 'staged'
  | 'unstaged'
  | 'staged_and_unstaged'
  | 'untracked'
  | 'conflicted';

export interface GitFileStatus {
  path: string;
  orig_path: string | null;
  x: string;
  y: string;
  category: GitFileCategory;
}

export interface GitCommit {
  hash: string;
  short_hash: string;
  committed_at: number;
  author: string;
  subject: string;
}

export interface GitStatus {
  repo_id: string;
  branch: string | null;
  detached: boolean;
  head_short: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  files: GitFileStatus[];
  commits: GitCommit[];
}

export interface VsCodeStatus {
  installed: boolean;
  code_path: string | null;
}

export interface VsCodeOpenResult {
  repo_id: string;
  target: string;
  project_name: string;
  task_title: string | null;
}

export interface DevCommand {
  id: string;
  project_id: string;
  repo_id: string;
  name: string;
  command: string;
  working_dir: string;
  timeout_seconds: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface DevCommandRun {
  id: string;
  command_id: string;
  started_at: number;
  finished_at: number;
  exit_code: number | null;
  timed_out: boolean;
  truncated: boolean;
  output: string;
  created_at: number;
  revision: number;
}

export interface DevCommandResult {
  run_id: string;
  exit_code: number | null;
  timed_out: boolean;
  truncated: boolean;
  output: string;
  duration_ms: number;
}

export type MatchRule = 'manual' | 'task_id_in_subject' | 'title_in_subject';

export interface CommitLink {
  id: string;
  repo_id: string;
  task_id: string;
  task_title: string | null;
  commit_hash: string;
  subject: string;
  matched_by: MatchRule;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface CommitSuggestion {
  commit_hash: string;
  subject: string;
  task_id: string;
  task_title: string;
  matched_by: MatchRule;
}

export type Severity = 'low' | 'medium' | 'high' | 'critical';
export type IssueStatus = 'open' | 'in_progress' | 'resolved' | 'closed';

export interface BuildIssue {
  id: string;
  project_id: string;
  repo_id: string | null;
  task_id: string | null;
  task_title: string | null;
  title: string;
  body: string;
  severity: Severity;
  status: IssueStatus;
  environment: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export type ReleaseStatus = 'planned' | 'released' | 'archived';

export interface ReleaseCheck {
  label: string;
  done: boolean;
}

export interface BuildRelease {
  id: string;
  project_id: string;
  repo_id: string | null;
  version: string;
  status: ReleaseStatus;
  notes: string;
  known_issues: string;
  checks: ReleaseCheck[];
  released_at: number | null;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface BuildSnippet {
  id: string;
  project_id: string;
  repo_id: string | null;
  title: string;
  language: string;
  code: string;
  source_ref: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface EnvNote {
  id: string;
  project_id: string;
  repo_id: string | null;
  title: string;
  body: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

// ---------- Build code surface (BN-1+) ----------

export interface RepoFileEntry {
  path: string;
  name: string;
  size_bytes: number;
  mtime: number;
}

export interface RepoFileList {
  repo_id: string;
  files: RepoFileEntry[];
  dirs?: string[];
  truncated: boolean;
}

export interface RepoFileContent {
  repo_id: string;
  path: string;
  name: string;
  content: string;
  size_bytes: number;
  mtime: number;
}

export interface RepoFileInfo {
  repo_id: string;
  path: string;
  name: string;
  exists: boolean;
  size_bytes: number | null;
  mtime: number | null;
}

export interface BuildEditorSettings {
  word_wrap: boolean;
  font_size: number;
  tab_size: number;
  auto_close: boolean;
  format_on_save_command_id: string | null;
}

export type DiffLineKind = 'context' | 'add' | 'del';

export interface DiffLine {
  kind: DiffLineKind;
  text: string;
}

export interface DiffHunk {
  old_start: number;
  old_len: number;
  new_start: number;
  new_len: number;
  lines: DiffLine[];
}

export interface ParsedDiffFile {
  old_path: string;
  new_path: string;
  change_kind: string;
  binary: boolean;
  hunks: DiffHunk[];
}

export interface RepoDiff {
  repo_id: string;
  staged: boolean;
  truncated: boolean;
  files: ParsedDiffFile[];
}

export interface BlameLine {
  line: number;
  author: string;
  author_time: number;
  commit_hash: string;
  summary: string;
  content: string;
}

export interface RepoFileBlame {
  repo_id: string;
  path: string;
  lines: BlameLine[];
  truncated: boolean;
}

export interface RepoSearchHit {
  path: string;
  line: number;
  col: number;
  line_text: string;
}

export interface RepoSearchResult {
  repo_id: string;
  query: string;
  hits: RepoSearchHit[];
  truncated: boolean;
  files_scanned: number;
  files_skipped: number;
}

export type DevRunStatus = 'running' | 'completed' | 'cancelled' | 'timed_out' | 'failed_to_start';

export interface DevRunSnapshot {
  job_id: string;
  command_id: string;
  repo_id: string;
  command_name: string;
  status: DevRunStatus;
  running: boolean;
  exit_code: number | null;
  timed_out: boolean;
  cancelled: boolean;
  truncated: boolean;
  output: string;
  started_at: number;
  finished_at: number | null;
  duration_ms: number;
  run_id: string | null;
}

// ---------- Build AI chat (BN-9, Stage E controls) ----------

export interface AiConfigInfo {
  enabled: boolean;
  base_url: string;
  model: string;
  provider_host: string | null;
  is_loopback: boolean;
}

export interface AiAttachmentInput {
  label: string;
  content: string;
}

export interface AiChatSession {
  id: string;
  project_id: string;
  title: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface AiChatMessage {
  id: string;
  session_id: string;
  role: 'system' | 'user' | 'assistant';
  content: string;
  attachments_json: string;
  created_at: number;
  revision: number;
}

export interface AiAuditEntry {
  id: string;
  project_id: string;
  session_id: string | null;
  provider_host: string;
  model: string;
  attachment_summary: string;
  prompt_chars: number;
  response_chars: number;
  created_at: number;
}

export interface AiSendResult {
  user_message: AiChatMessage;
  assistant_message: AiChatMessage;
  audit: AiAuditEntry;
}

// ---------- Build Studio LSP client (BI-4) ----------

export type LspDiagnosticSeverity = 'error' | 'warning' | 'information' | 'hint';

export interface LspPosition {
  line: number;
  character: number;
}

export interface LspRange {
  start: LspPosition;
  end: LspPosition;
}

export interface LspDiagnostic {
  path: string;
  range: LspRange;
  severity: LspDiagnosticSeverity | null;
  message: string;
  source: string | null;
}

export interface BuildLspDiagnosticsPayload {
  repo_id: string;
  diagnostics: LspDiagnostic[];
}

export interface LspStatus {
  repo_id: string;
  language: string;
  running: boolean;
  server_command: string[];
}

export interface LspLocation {
  uri: string;
  range: LspRange;
}

export interface LspHover {
  contents: string;
  range: LspRange | null;
}

export interface LspCompletionItem {
  label: string;
  kind: number | null;
  detail: string | null;
}

export interface LspCompletion {
  is_incomplete: boolean;
  items: LspCompletionItem[];
}

export interface LspFileChange {
  path: string;
  new_text: string;
}

export interface LspRenamePreview {
  changes: LspFileChange[];
}

export interface LspCodeAction {
  title: string;
  kind: string | null;
  command: string | null;
}

export interface RepoReplaceLinePreview {
  line: number;
  before: string;
  after: string;
}

export interface RepoReplaceFilePreview {
  path: string;
  mtime: number;
  size_bytes: number;
  match_count: number;
  previews: RepoReplaceLinePreview[];
}

export interface RepoReplacePreview {
  repo_id: string;
  query: string;
  replacement: string;
  files: RepoReplaceFilePreview[];
  total_matches: number;
  files_scanned: number;
  files_skipped: number;
  truncated: boolean;
}

export interface RepoReplaceTarget {
  path: string;
  expected_mtime: number;
  expected_size: number;
}

export interface RepoReplaceApplyResult {
  repo_id: string;
  files_updated: number;
  replacements_applied: number;
  conflicts: string[];
}