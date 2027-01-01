//! Thin IPC adapters (P-02): validation + DTO mapping only. Domain rules
//! live in `core`; every mutation goes through a repository transaction
//! (cache write + outbox enqueue together, D-018) and broadcasts
//! `workspace-changed` so all windows refresh.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::domain::{self, ArtifactLink, Decision, FileRef, Milestone, Note, Phase, Priority, Project, RecurrenceFreq, ResearchSource, SavedView, Tag, Task, TaskDependency, TaskStatus, TimeEntry};
use crate::core::rules::{self, ApprovalMode, GateCheck, Rule, RuleAction, RuleActionKind, RuleProposal, RuleRun, RuleTrigger, RuleWithActions};
use crate::core::workspace::{self, TabRef, WindowState};
use crate::core::{automation, backup, build_service, container_search, create_studio, editor_library, editor_settings, editor_store, editor_workspace, files, graph, health, integrations, keys, persistence, portfolio, repositories, reporting, reports, research_studio, schedule, search, settings};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::window;

#[derive(Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub schema_version: u32,
}

/// Lazily opened client cache (Phase 4 runtime init): the first DB command
/// loads the D-030 Keychain key and opens/migrates the cache, so launching
/// the shell never prompts for Keychain access on its own. The key is
/// retained alongside the connection for backup validate/restore (Phase 5).
#[derive(Default)]
struct DbInner {
    conn: Option<Connection>,
    key: Option<[u8; 32]>,
}

#[derive(Default)]
pub struct DbState {
    inner: Mutex<DbInner>,
}

impl DbState {
    pub fn cache_path(app: &AppHandle) -> AppResult<PathBuf> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::new(ErrorKind::Io, format!("app data dir: {e}")))?;
        Ok(dir.join("ngworkbench-cache.db"))
    }

    fn ensure_open(&self, inner: &mut DbInner, app: &AppHandle) -> AppResult<()> {
        if inner.conn.is_some() {
            return Ok(());
        }
        let path = Self::cache_path(app)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::new(ErrorKind::Io, format!("app data dir: {e}")))?;
        }
        let key = keys::load_or_create_key(&keys::KeychainStore, "NgWorkbench", "cache-db-key")?;
        inner.key = Some(key);
        inner.conn = Some(persistence::open_cache(&path, &key)?);
        Ok(())
    }

    fn lock(&self) -> AppResult<std::sync::MutexGuard<'_, DbInner>> {
        self.inner
            .lock()
            .map_err(|_| AppError::new(ErrorKind::Db, "database lock poisoned"))
    }

    pub fn with_conn<R>(
        &self,
        app: &AppHandle,
        f: impl FnOnce(&Connection) -> AppResult<R>,
    ) -> AppResult<R> {
        let mut inner = self.lock()?;
        self.ensure_open(&mut inner, app)?;
        f(inner.conn.as_ref().expect("cache connection initialised above"))
    }

    pub fn encryption_key(&self, app: &AppHandle) -> AppResult<[u8; 32]> {
        let mut inner = self.lock()?;
        self.ensure_open(&mut inner, app)?;
        Ok(inner.key.expect("key initialised above"))
    }

    /// Guarded restore (Phase 5): refuses while outbox ops are pending
    /// (D-018 would lose them), then swaps the cache file under the live
    /// connection and reopens it with the retained key.
    pub fn restore_from_backup(&self, app: &AppHandle, source: &Path) -> AppResult<()> {
        let mut inner = self.lock()?;
        self.ensure_open(&mut inner, app)?;
        let path = Self::cache_path(app)?;
        let key = inner.key.expect("key initialised above");
        let old = inner.conn.take();
        drop(old);
        for suffix in ["db-wal", "db-shm"] {
            let _ = std::fs::remove_file(path.with_extension(suffix));
        }
        std::fs::copy(source, &path).map_err(|e| {
            AppError::new(ErrorKind::Io, format!("restore cache backup: {e}"))
        })?;
        inner.conn = Some(persistence::open_cache(&path, &key)?);
        Ok(())
    }
}

fn emit_changed(app: &AppHandle) {
    let _ = app.emit("workspace-changed", ());
}

fn require_project(conn: &Connection, id: &str) -> AppResult<Project> {
    repositories::get_project(conn, id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))
}

#[tauri::command]
pub fn app_info() -> AppResult<AppInfo> {
    Ok(AppInfo {
        name: "NgWorkbench".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        schema_version: persistence::LATEST_SCHEMA_VERSION,
    })
}

#[tauri::command]
pub fn open_workspace_window(app: AppHandle, label: String) -> AppResult<String> {
    window::create_workspace_window(&app, &label)?;
    Ok(label)
}

#[tauri::command]
pub fn new_workspace_window(app: AppHandle) -> AppResult<String> {
    let existing: Vec<String> = app.webview_windows().keys().cloned().collect();
    let label = window::next_window_label(&existing);
    window::create_workspace_window(&app, &label)?;
    Ok(label)
}

#[tauri::command]
pub fn list_windows(app: AppHandle) -> AppResult<Vec<String>> {
    Ok(app.webview_windows().keys().cloned().collect())
}

// ---------- Projects ----------

#[tauri::command]
pub fn create_project(
    state: State<'_, DbState>,
    app: AppHandle,
    name: String,
    root_path: String,
    description: Option<String>,
) -> AppResult<Project> {
    let project = state.with_conn(&app, |conn| {
        let mut p = Project::new(&name, &root_path)?;
        p.description = description.unwrap_or_default();
        p.position = repositories::next_position(conn, "project")?;
        repositories::create_project(conn, &p)?;
        Ok(p)
    })?;
    emit_changed(&app);
    Ok(project)
}

#[tauri::command]
pub fn list_projects(state: State<'_, DbState>, app: AppHandle) -> AppResult<Vec<Project>> {
    state.with_conn(&app, |conn| repositories::list_projects(conn))
}

#[tauri::command]
pub fn get_project(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Project>> {
    state.with_conn(&app, |conn| repositories::get_project(conn, &id))
}

#[tauri::command]
pub fn delete_project(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_project(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Tasks ----------

#[tauri::command]
pub fn create_task(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    parent_task_id: Option<String>,
    estimate_minutes: Option<i64>,
) -> AppResult<Task> {
    // The task write and the task-created rules commit or roll back together
    // (automation::create_task owns the transaction).
    let task = state.with_conn(&app, |conn| {
        automation::create_task(conn, &project_id, &title, parent_task_id, estimate_minutes)
    })?;
    emit_changed(&app);
    Ok(task)
}

#[tauri::command]
pub fn list_tasks(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Task>> {
    state.with_conn(&app, |conn| repositories::list_tasks(conn, &project_id))
}

#[tauri::command]
pub fn list_all_tasks(state: State<'_, DbState>, app: AppHandle) -> AppResult<Vec<Task>> {
    state.with_conn(&app, |conn| repositories::list_all_tasks(conn))
}

#[tauri::command]
pub fn get_task(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Task>> {
    state.with_conn(&app, |conn| repositories::get_task(conn, &id))
}

#[tauri::command]
pub fn set_task_status(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    status: String,
) -> AppResult<Task> {
    let task_status = TaskStatus::parse(&status)?;
    // Gate checks, the status write and the status-change rules commit or roll
    // back together (automation::set_task_status owns the transaction).
    let result = state.with_conn(&app, |conn| {
        automation::set_task_status(conn, &id, task_status)
    });
    // Also emitted when a gate blocks the move: the blocked attempt is in the
    // run history, so open views should refresh.
    emit_changed(&app);
    result
}

/// Sets or clears a task's repeat rule (Stage A). With `freq` = null the rule
/// is cleared and any interval/until values are ignored.
#[tauri::command]
pub fn set_task_recurrence(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
    freq: Option<String>,
    interval: i64,
    until: Option<i64>,
) -> AppResult<Task> {
    let (freq, interval, until) = match freq {
        Some(s) => (Some(RecurrenceFreq::parse(&s)?), interval, until),
        None => (None, 1, None),
    };
    let task = state.with_conn(&app, |conn| {
        repositories::set_task_recurrence(conn, &task_id, freq, interval, until)
    })?;
    emit_changed(&app);
    Ok(task)
}

/// Schedules or unschedules a task on a day (Stage A: weekly planner).
#[tauri::command]
pub fn set_task_due_date(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    due_date: Option<i64>,
) -> AppResult<Task> {
    let task = state.with_conn(&app, |conn| repositories::set_task_due_date(conn, &id, due_date))?;
    emit_changed(&app);
    Ok(task)
}

// ---------- Time tracking (Stage A) ----------

#[tauri::command]
pub fn create_time_entry(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    task_id: Option<String>,
    comment: String,
) -> AppResult<TimeEntry> {
    let entry = state.with_conn(&app, |conn| {
        reporting::create_time_entry(conn, &project_id, task_id, &comment)
    })?;
    emit_changed(&app);
    Ok(entry)
}

/// Logs a completed time entry without a timer (Stage A: manual entry).
#[tauri::command]
pub fn log_time_entry(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    task_id: Option<String>,
    start_ts: i64,
    end_ts: i64,
    comment: String,
) -> AppResult<TimeEntry> {
    let entry = state.with_conn(&app, |conn| {
        reporting::log_time_entry(
            conn,
            &project_id,
            task_id,
            start_ts,
            end_ts,
            &comment,
            domain::now_ms(),
        )
    })?;
    emit_changed(&app);
    Ok(entry)
}

#[tauri::command]
pub fn stop_time_entry(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<TimeEntry> {
    let entry = state.with_conn(&app, |conn| repositories::stop_time_entry(conn, &id))?;
    emit_changed(&app);
    Ok(entry)
}

#[tauri::command]
pub fn list_time_entries(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<TimeEntry>> {
    state.with_conn(&app, |conn| repositories::list_time_entries(conn, &project_id))
}

#[tauri::command]
pub fn list_time_entries_for_task(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
) -> AppResult<Vec<TimeEntry>> {
    state
        .with_conn(&app, |conn| repositories::list_time_entries_for_task(conn, &task_id))
}

// ---------- Decision log (Stage A) ----------

#[tauri::command]
pub fn create_decision(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    body: String,
) -> AppResult<Decision> {
    let decision = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let d = Decision::new(&project_id, &title, &body)?;
        repositories::create_decision(conn, &d)?;
        Ok(d)
    })?;
    emit_changed(&app);
    Ok(decision)
}

#[tauri::command]
pub fn list_decisions(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Decision>> {
    state.with_conn(&app, |conn| repositories::list_decisions(conn, &project_id))
}

#[tauri::command]
pub fn get_decision(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Decision>> {
    state.with_conn(&app, |conn| repositories::get_decision(conn, &id))
}

// ---------- Rules / automation (Stage A) ----------

fn parse_optional_status(value: Option<String>) -> AppResult<Option<TaskStatus>> {
    match value {
        Some(s) => Ok(Some(TaskStatus::parse(&s)?)),
        None => Ok(None),
    }
}

fn parse_optional_priority(value: Option<String>) -> AppResult<Option<Priority>> {
    match value {
        Some(s) => Ok(Some(Priority::parse(&s)?)),
        None => Ok(None),
    }
}

#[tauri::command]
pub fn create_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
    trigger_kind: String,
    trigger_from_status: Option<String>,
    trigger_to_status: Option<String>,
    condition_priority: Option<String>,
    condition_status: Option<String>,
    gate_check: Option<String>,
    approval_mode: String,
    actions: Vec<rules::RuleActionInput>,
) -> AppResult<RuleWithActions> {
    let trigger = RuleTrigger::parse(&trigger_kind)?;
    let approval = ApprovalMode::parse(&approval_mode)?;
    let from = parse_optional_status(trigger_from_status)?;
    let to = parse_optional_status(trigger_to_status)?;
    let cond_priority = parse_optional_priority(condition_priority)?;
    let cond_status = parse_optional_status(condition_status)?;
    let gate = match gate_check {
        Some(value) => Some(GateCheck::parse(&value)?),
        None => None,
    };
    let record = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let mut rule = Rule::new(&project_id, &name, trigger, approval)?;
        rule.trigger_from_status = from;
        rule.trigger_to_status = to;
        rule.condition_priority = cond_priority;
        rule.condition_status = cond_status;
        rule.gate_check = gate;
        rule.position = repositories::next_position(conn, "rule")?;
        let built: Vec<RuleAction> = actions
            .iter()
            .enumerate()
            .map(|(idx, input)| {
                let kind = RuleActionKind::parse(&input.kind)?;
                RuleAction::new(&rule.id, kind, &input.value, idx as i64)
            })
            .collect::<AppResult<Vec<RuleAction>>>()?;
        automation::create_rule(conn, &rule, &built)
    })?;
    emit_changed(&app);
    Ok(record)
}

#[tauri::command]
pub fn list_rules(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<RuleWithActions>> {
    state.with_conn(&app, |conn| automation::list_rules(conn, &project_id))
}

#[tauri::command]
pub fn get_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<RuleWithActions>> {
    state.with_conn(&app, |conn| automation::get_rule(conn, &id))
}

#[tauri::command]
pub fn set_rule_enabled(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    enabled: bool,
) -> AppResult<RuleWithActions> {
    let record = state.with_conn(&app, |conn| automation::set_rule_enabled(conn, &id, enabled))?;
    emit_changed(&app);
    Ok(record)
}

#[tauri::command]
pub fn delete_rule(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| automation::soft_delete_rule(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn preview_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    rule_id: String,
) -> AppResult<rules::RulePreview> {
    state.with_conn(&app, |conn| automation::preview_rule(conn, &rule_id))
}

#[tauri::command]
pub fn run_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    rule_id: String,
) -> AppResult<rules::ManualRunReport> {
    let report = state.with_conn(&app, |conn| automation::run_rule(conn, &rule_id))?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn list_pending_rule_proposals(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<RuleProposal>> {
    state.with_conn(&app, |conn| automation::list_pending_rule_proposals(conn, &project_id))
}

#[tauri::command]
pub fn approve_rule_proposal(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<RuleProposal> {
    let proposal = state.with_conn(&app, |conn| automation::approve_rule_proposal(conn, &id))?;
    emit_changed(&app);
    Ok(proposal)
}

#[tauri::command]
pub fn reject_rule_proposal(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<RuleProposal> {
    let proposal = state.with_conn(&app, |conn| automation::reject_rule_proposal(conn, &id))?;
    emit_changed(&app);
    Ok(proposal)
}

#[tauri::command]
pub fn list_rule_runs(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    limit: Option<i64>,
) -> AppResult<Vec<RuleRun>> {
    state.with_conn(&app, |conn| {
        automation::list_rule_runs(conn, &project_id, limit.unwrap_or(30))
    })
}

// ---------- Notes (metadata only; file content is Phase 5, D-015) ----------

#[tauri::command]
pub fn create_note(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    relative_path: String,
) -> AppResult<Note> {
    let note = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let n = Note::new(&project_id, &title, &relative_path)?;
        repositories::create_note(conn, &n)?;
        Ok(n)
    })?;
    emit_changed(&app);
    Ok(note)
}

#[tauri::command]
pub fn list_notes(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Note>> {
    state.with_conn(&app, |conn| repositories::list_notes(conn, &project_id))
}

#[tauri::command]
pub fn get_note(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Note>> {
    state.with_conn(&app, |conn| repositories::get_note(conn, &id))
}

// ---------- Milestones / phases / task dependencies (Stage A) ----------

#[tauri::command]
pub fn create_milestone(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
    due_date: Option<i64>,
) -> AppResult<Milestone> {
    let milestone = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let mut m = Milestone::new(&project_id, &name)?;
        m.due_date = due_date;
        m.position = repositories::next_position(conn, "milestone")?;
        repositories::create_milestone(conn, &m)?;
        Ok(m)
    })?;
    emit_changed(&app);
    Ok(milestone)
}

#[tauri::command]
pub fn list_milestones(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Milestone>> {
    state.with_conn(&app, |conn| repositories::list_milestones(conn, &project_id))
}

#[tauri::command]
pub fn get_milestone(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Milestone>> {
    state.with_conn(&app, |conn| repositories::get_milestone(conn, &id))
}

#[tauri::command]
pub fn delete_milestone(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_milestone(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn create_phase(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
) -> AppResult<Phase> {
    let phase = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let mut p = Phase::new(&project_id, &name)?;
        p.position = repositories::next_position(conn, "phase")?;
        repositories::create_phase(conn, &p)?;
        Ok(p)
    })?;
    emit_changed(&app);
    Ok(phase)
}

#[tauri::command]
pub fn list_phases(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Phase>> {
    state.with_conn(&app, |conn| repositories::list_phases(conn, &project_id))
}

#[tauri::command]
pub fn get_phase(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Phase>> {
    state.with_conn(&app, |conn| repositories::get_phase(conn, &id))
}

#[tauri::command]
pub fn delete_phase(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_phase(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn create_task_dependency(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
    depends_on_task_id: String,
) -> AppResult<TaskDependency> {
    let dep = state.with_conn(&app, |conn| {
        repositories::get_task(conn, &task_id)?
            .filter(|t| t.deleted_at.is_none())
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
        repositories::get_task(conn, &depends_on_task_id)?
            .filter(|t| t.deleted_at.is_none())
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "dependency task not found"))?;
        let d = TaskDependency::new(&task_id, &depends_on_task_id)?;
        repositories::create_task_dependency(conn, &d)?;
        Ok(d)
    })?;
    emit_changed(&app);
    Ok(dep)
}

#[tauri::command]
pub fn list_task_dependencies(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
) -> AppResult<Vec<TaskDependency>> {
    state.with_conn(&app, |conn| repositories::list_task_dependencies(conn, &task_id))
}

#[tauri::command]
pub fn delete_task_dependency(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::delete_task_dependency(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Artifact graph (D-016) ----------

#[tauri::command]
pub fn create_link(
    state: State<'_, DbState>,
    app: AppHandle,
    source_id: String,
    source_type: String,
    target_id: String,
    target_type: String,
    relation: String,
) -> AppResult<ArtifactLink> {
    let link = state.with_conn(&app, |conn| {
        let l = ArtifactLink::new(
            &source_id,
            &source_type,
            &target_id,
            &target_type,
            &relation,
        )?;
        graph::create_link(conn, &l)?;
        Ok(l)
    })?;
    emit_changed(&app);
    Ok(link)
}

#[tauri::command]
pub fn list_outgoing(
    state: State<'_, DbState>,
    app: AppHandle,
    source_id: String,
    source_type: String,
) -> AppResult<Vec<ArtifactLink>> {
    state.with_conn(&app, |conn| graph::outgoing(conn, &source_id, &source_type))
}

#[tauri::command]
pub fn list_backlinks(
    state: State<'_, DbState>,
    app: AppHandle,
    target_id: String,
    target_type: String,
) -> AppResult<Vec<ArtifactLink>> {
    state.with_conn(&app, |conn| graph::backlinks(conn, &target_id, &target_type))
}

#[tauri::command]
pub fn list_broken_links(state: State<'_, DbState>, app: AppHandle) -> AppResult<Vec<ArtifactLink>> {
    state.with_conn(&app, |conn| graph::broken_links(conn))
}

// ---------- Window sessions + cross-window open (D-014 / D-032) ----------

#[tauri::command]
pub fn save_window_session(
    state: State<'_, DbState>,
    app: AppHandle,
    label: String,
    window_state: WindowState,
) -> AppResult<()> {
    state.with_conn(&app, |conn| {
        workspace::save_window_session(conn, &label, &window_state)
    })
}

#[tauri::command]
pub fn load_window_session(
    state: State<'_, DbState>,
    app: AppHandle,
    label: String,
) -> AppResult<WindowState> {
    state.with_conn(&app, |conn| match workspace::load_window_session(conn, &label)? {
        Some(stored) => workspace::sanitize_window_state(conn, &stored),
        None => Ok(WindowState::default()),
    })
}

/// Clarified D-014 default open: if another window has this artifact open,
/// focus that window and tell it to activate the tab. Returns its label.
#[tauri::command]
pub fn focus_artifact(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
    exclude_label: String,
) -> AppResult<Option<String>> {
    let found = state.with_conn(&app, |conn| {
        workspace::find_artifact_window(conn, &entity_type, &entity_id, &exclude_label)
    })?;
    if let Some(label) = &found {
        let _ = window::focus_window(&app, label);
        let _ = app.emit_to(
            label.as_str(),
            "activate-artifact",
            TabRef {
                entity_type: entity_type.clone(),
                entity_id: entity_id.clone(),
            },
        );
    }
    Ok(found)
}

/// Explicit "Open in New Window": seed the new window's session in the DB
/// before creating the window, so its first render restores the artifact
/// tab race-free (D-032). The only duplicate-open path.
#[tauri::command]
pub fn open_artifact_in_new_window(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
) -> AppResult<String> {
    let existing: Vec<String> = app.webview_windows().keys().cloned().collect();
    let label = window::next_window_label(&existing);
    let tab = TabRef {
        entity_type: entity_type.clone(),
        entity_id: entity_id.clone(),
    };
    state.with_conn(&app, |conn| {
        let active_project_id = match entity_type.as_str() {
            "project" => require_project(conn, &entity_id)?.id,
            "task" => repositories::get_task(conn, &entity_id)?
                .filter(|t| t.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?
                .project_id,
            "note" => repositories::get_note(conn, &entity_id)?
                .filter(|n| n.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))?
                .project_id,
            "container" => repositories::get_container(conn, &entity_id)?
                .filter(|c| c.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?
                .project_id,
            "build_file" => {
                let (repo_id, _) = crate::core::build::parse_build_file_tab_id(&entity_id)
                    .ok_or_else(|| {
                        AppError::new(ErrorKind::Validation, "malformed build_file artifact id")
                    })?;
                repositories::get_build_repo(conn, &repo_id)?
                    .filter(|r| r.deleted_at.is_none())
                    .ok_or_else(|| AppError::new(ErrorKind::NotFound, "repository not found"))?
                    .project_id
            }
            "research_source" => repositories::get_research_source(conn, &entity_id)?
                .filter(|s| s.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "research source not found"))?
                .project_id,
            "decision_log" => repositories::get_decision(conn, &entity_id)?
                .filter(|d| d.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "decision not found"))?
                .project_id,
            _ => {
                return Err(AppError::new(
                    ErrorKind::Validation,
                    format!("unknown artifact type: {entity_type}"),
                ))
            }
        };
        // Land on the owning studio (the tab wins either way, but the sidebar
        // selection should match the artifact being opened).
        let active_studio = match entity_type.as_str() {
            "note" | "research_source" => "research",
            "container" => "create",
            "build_file" => "build",
            _ => "plan",
        }
        .to_string();
        workspace::save_window_session(
            conn,
            &label,
            &WindowState {
                active_project_id: Some(active_project_id),
                active_studio,
                tabs: vec![tab.clone()],
                active_tab: Some(tab),
                inspector_open: true,
            },
        )
    })?;
    window::create_workspace_window(&app, &label)?;
    Ok(label)
}

// ---------- Filesystem service (Phase 5, D-034) ----------

#[tauri::command]
pub fn rescan_project(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<files::RescanReport> {
    let report = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        files::rescan_project(conn, &project)
    })?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn relocate_project(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    new_root_path: String,
) -> AppResult<files::RescanReport> {
    let report = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        files::relocate_project(conn, &project, &new_root_path)
    })?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn import_file(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    source_path: String,
    dest_dir: String,
) -> AppResult<FileRef> {
    let file_ref = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        files::import_file(conn, &project, Path::new(&source_path), &dest_dir)
    })?;
    emit_changed(&app);
    Ok(file_ref)
}

#[tauri::command]
pub fn list_files(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<FileRef>> {
    state.with_conn(&app, |conn| repositories::list_file_refs(conn, &project_id))
}

#[tauri::command]
pub fn trash_file(
    state: State<'_, DbState>,
    app: AppHandle,
    file_ref_id: String,
) -> AppResult<String> {
    let dest = state.with_conn(&app, |conn| {
        let file_ref = repositories::get_file_ref(conn, &file_ref_id)?
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "file_ref not found"))?;
        let project = require_project(conn, &file_ref.project_id)?;
        files::trash_file(conn, &project, &file_ref)
    })?;
    emit_changed(&app);
    Ok(dest)
}

// ---------- Search (Phase 5, D-034/O-08) ----------

#[tauri::command]
pub fn rebuild_search_index(state: State<'_, DbState>, app: AppHandle) -> AppResult<usize> {
    state.with_conn(&app, |conn| search::rebuild_index(conn))
}

#[tauri::command]
pub fn search_queries(
    state: State<'_, DbState>,
    app: AppHandle,
    query: String,
) -> AppResult<Vec<search::SearchHit>> {
    state.with_conn(&app, |conn| {
        search::rebuild_index(conn)?;
        search::search(conn, &query)
    })
}

// ---------- Backup boundary (Phase 5; server backups at S4) ----------

#[tauri::command]
pub fn export_cache_backup(
    state: State<'_, DbState>,
    app: AppHandle,
    destination: String,
) -> AppResult<String> {
    let dest = PathBuf::from(&destination);
    let source = DbState::cache_path(&app)?;
    state.with_conn(&app, |conn| backup::export_cache(conn, &source, &dest))?;
    Ok(destination)
}

#[tauri::command]
pub fn validate_cache_backup(
    state: State<'_, DbState>,
    app: AppHandle,
    path: String,
) -> AppResult<backup::BackupInfo> {
    let key = state.encryption_key(&app)?;
    backup::validate_backup(Path::new(&path), &key)
}

#[tauri::command]
pub fn restore_cache_backup(
    state: State<'_, DbState>,
    app: AppHandle,
    path: String,
) -> AppResult<()> {
    state.restore_from_backup(&app, Path::new(&path))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Deleted-project recovery (Phase 5, D-034/O-04) ----------

#[tauri::command]
pub fn list_deleted_projects(
    state: State<'_, DbState>,
    app: AppHandle,
) -> AppResult<Vec<Project>> {
    state.with_conn(&app, |conn| repositories::list_deleted_projects(conn))
}

#[tauri::command]
pub fn restore_project(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::restore_project(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Integration ports (Phase 5: registry + status only) ----------

#[tauri::command]
pub fn list_integration_ports() -> AppResult<Vec<integrations::PortInfo>> {
    Ok(integrations::list_ports())
}

// ---------- Saved views (Stage A) ----------

#[tauri::command]
pub fn create_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
    filter_json: String,
) -> AppResult<SavedView> {
    let view = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let v = SavedView::new(&project_id, &name, &filter_json)?;
        repositories::create_saved_view(conn, &v)?;
        Ok(v)
    })?;
    emit_changed(&app);
    Ok(view)
}

#[tauri::command]
pub fn list_saved_views(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<SavedView>> {
    state.with_conn(&app, |conn| repositories::list_saved_views(conn, &project_id))
}

#[tauri::command]
pub fn get_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<SavedView>> {
    state.with_conn(&app, |conn| repositories::get_saved_view(conn, &id))
}

#[tauri::command]
pub fn delete_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_saved_view(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Critical path + schedule impact (Stage A) ----------

#[tauri::command]
pub fn get_critical_path(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<schedule::CriticalPathResult> {
    state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let tasks = repositories::list_tasks(conn, &project_id)?;
        // Gather all dependencies for the project's tasks
        let mut deps = Vec::new();
        for task in &tasks {
            let task_deps = repositories::list_task_dependencies(conn, &task.id)?;
            deps.extend(task_deps);
        }
        // Use project created_at as the schedule start baseline
        let project = repositories::get_project(conn, &project_id)?
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
        schedule::compute_critical_path(&tasks, &deps, project.created_at)
    })
}

#[tauri::command]
pub fn preview_schedule_impact(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
    new_due_date: i64,
) -> AppResult<schedule::ScheduleImpactResult> {
    state.with_conn(&app, |conn| {
        let task = repositories::get_task(conn, &task_id)?
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
        let tasks = repositories::list_tasks(conn, &task.project_id)?;
        let mut deps = Vec::new();
        for t in &tasks {
            let task_deps = repositories::list_task_dependencies(conn, &t.id)?;
            deps.extend(task_deps);
        }
        schedule::preview_schedule_impact(&tasks, &deps, &task_id, new_due_date)
    })
}

// ---------- Portfolio health (Stage A) ----------

/// Health for every live project. Thresholds default to 7 (stalled) and 14
/// (inactive) days; both must be whole days in 1..=365.
#[tauri::command]
pub fn get_portfolio_health(
    state: State<'_, DbState>,
    app: AppHandle,
    stalled_days: Option<i64>,
    inactive_days: Option<i64>,
) -> AppResult<Vec<health::ProjectHealth>> {
    let thresholds = health::HealthThresholds::new(
        stalled_days.unwrap_or(health::DEFAULT_STALLED_DAYS),
        inactive_days.unwrap_or(health::DEFAULT_INACTIVE_DAYS),
    )?;
    state.with_conn(&app, |conn| {
        portfolio::portfolio_health(conn, &thresholds, domain::now_ms())
    })
}

// ---------- Time reports (Stage A) ----------

#[tauri::command]
pub fn get_time_report(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    tz_offset_minutes: i64,
) -> AppResult<reports::TimeReport> {
    state.with_conn(&app, |conn| {
        reporting::get_time_report(conn, &project_id, tz_offset_minutes, domain::now_ms())
    })
}

// ---------- Create studio containers (Stage B) ----------

#[tauri::command]
pub fn create_container(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    kind: String,
    title: String,
) -> AppResult<create_studio::ContainerInfo> {
    let created = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        create_studio::create_container(conn, &project, &kind, &title)
    })?;
    emit_changed(&app);
    Ok(created)
}

#[tauri::command]
pub fn list_containers(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<create_studio::ContainerInfo>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        create_studio::list_containers(conn, &project)
    })
}

#[tauri::command]
pub fn get_container(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<create_studio::ContainerInfo> {
    state.with_conn(&app, |conn| create_studio::get_container(conn, &id))
}

#[tauri::command]
pub fn delete_container(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<create_studio::TrashOutcome> {
    let app_data = app_data_dir(&app)?;
    let outcome =
        state.with_conn(&app, |conn| create_studio::trash_container(conn, &app_data, &id))?;
    emit_changed(&app);
    Ok(outcome)
}

#[tauri::command]
pub fn duplicate_container(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<create_studio::ContainerInfo> {
    let app_data = app_data_dir(&app)?;
    let created = state.with_conn(&app, |conn| {
        create_studio::duplicate_container(conn, &app_data, &id)
    })?;
    emit_changed(&app);
    Ok(created)
}

#[tauri::command]
pub fn rename_container(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    title: String,
    rename_file: bool,
) -> AppResult<create_studio::ContainerInfo> {
    let updated = state.with_conn(&app, |conn| {
        create_studio::rename_container(conn, &id, &title, rename_file)
    })?;
    emit_changed(&app);
    Ok(updated)
}

#[tauri::command]
pub fn move_container(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    target_project_id: String,
) -> AppResult<create_studio::MoveOutcome> {
    let outcome = state.with_conn(&app, |conn| {
        create_studio::move_container(conn, &id, &target_project_id)
    })?;
    emit_changed(&app);
    Ok(outcome)
}

#[tauri::command]
pub fn list_trashed_containers(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: Option<String>,
) -> AppResult<Vec<create_studio::TrashedContainerInfo>> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        create_studio::list_trashed_containers(conn, &app_data, project_id.as_deref())
    })
}

#[tauri::command]
pub fn restore_container(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<create_studio::RestoreOutcome> {
    let app_data = app_data_dir(&app)?;
    let outcome =
        state.with_conn(&app, |conn| create_studio::restore_container(conn, &app_data, &id))?;
    emit_changed(&app);
    Ok(outcome)
}

#[tauri::command]
pub fn open_container_external(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| create_studio::open_container_external(conn, &id))
}

#[tauri::command]
pub fn export_container(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    dest_dir: String,
) -> AppResult<String> {
    state.with_conn(&app, |conn| {
        create_studio::export_container(conn, &id, &dest_dir)
    })
}

#[tauri::command]
pub fn list_container_templates() -> Vec<create_studio::ContainerTemplate> {
    create_studio::list_templates().to_vec()
}

#[tauri::command]
pub fn apply_container_template(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    template_id: String,
) -> AppResult<Vec<create_studio::ContainerInfo>> {
    let created = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        create_studio::apply_template(conn, &project, &template_id)
    })?;
    emit_changed(&app);
    Ok(created)
}

// ---------- Create studio library (E8) ----------

#[tauri::command]
pub fn record_container_opened(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    window_label: Option<String>,
) -> AppResult<()> {
    state.with_conn(&app, |conn| {
        editor_library::record_container_opened(conn, &id, window_label.as_deref())
    })
}

#[tauri::command]
pub fn set_container_pinned(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    pinned: bool,
) -> AppResult<()> {
    state.with_conn(&app, |conn| editor_library::set_container_pinned(conn, &id, pinned))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn list_container_library(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: Option<String>,
) -> AppResult<editor_library::ContainerLibrary> {
    state.with_conn(&app, |conn| {
        let scope = match project_id.as_deref() {
            Some(pid) => Some(require_project(conn, pid)?.id),
            None => None,
        };
        editor_library::list_container_library(conn, scope.as_deref())
    })
}

// ---------- Cross-container search (E9) ----------

#[tauri::command]
pub fn refresh_container_search(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: Option<String>,
) -> AppResult<container_search::ContainerSearchRefresh> {
    state.with_conn(&app, |conn| {
        let scope = match project_id.as_deref() {
            Some(pid) => Some(require_project(conn, pid)?.id),
            None => None,
        };
        container_search::refresh(conn, scope.as_deref())
    })
}

#[tauri::command]
pub fn search_containers(
    state: State<'_, DbState>,
    app: AppHandle,
    query: String,
    project_id: Option<String>,
) -> AppResult<container_search::ContainerSearchResult> {
    state.with_conn(&app, |conn| {
        let scope = match project_id.as_deref() {
            Some(pid) => Some(require_project(conn, pid)?.id),
            None => None,
        };
        container_search::search_containers(conn, scope.as_deref(), &query)
    })
}

// ---------- Create studio editors (Stage B) ----------

#[tauri::command]
pub fn read_container_content(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<create_studio::ContainerContent> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        // Opening a file removes leftovers of an earlier failed save first.
        editor_workspace::cleanup_uncommitted_for_container(&app_data, conn, &id);
        create_studio::read_container_content(conn, &id)
    })
}

#[tauri::command]
pub fn save_container_content(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    content: String,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
    window_label: Option<String>,
) -> AppResult<editor_workspace::SaveOutcome> {
    let app_data = app_data_dir(&app)?;
    let outcome = state.with_conn(&app, |conn| {
        editor_workspace::save_container_content(
            &app_data,
            conn,
            &id,
            &content,
            expected_mtime,
            expected_size,
            window_label.as_deref(),
        )
    })?;
    if matches!(outcome, editor_workspace::SaveOutcome::Saved { .. }) {
        emit_changed(&app);
    }
    Ok(outcome)
}

#[tauri::command]
pub fn get_container_disk_state(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
) -> AppResult<editor_workspace::ContainerDiskState> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        editor_workspace::cleanup_uncommitted_for_container(&app_data, conn, &container_id);
        editor_workspace::get_container_disk_state(conn, &container_id)
    })
}

#[tauri::command]
pub fn save_container_content_as_copy(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    content: String,
    window_label: Option<String>,
) -> AppResult<editor_workspace::SaveOutcome> {
    let app_data = app_data_dir(&app)?;
    let outcome = state.with_conn(&app, |conn| {
        editor_workspace::save_container_content_as_copy(
            &app_data,
            conn,
            &container_id,
            &content,
            window_label.as_deref(),
        )
    })?;
    if matches!(outcome, editor_workspace::SaveOutcome::Saved { .. }) {
        emit_changed(&app);
    }
    Ok(outcome)
}

#[tauri::command]
pub fn overwrite_container_content(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    content: String,
    seen_mtime: i64,
    seen_size: i64,
    window_label: Option<String>,
) -> AppResult<editor_workspace::SaveOutcome> {
    let app_data = app_data_dir(&app)?;
    let outcome = state.with_conn(&app, |conn| {
        editor_workspace::overwrite_container_content(
            &app_data,
            conn,
            &container_id,
            &content,
            seen_mtime,
            seen_size,
            window_label.as_deref(),
        )
    })?;
    if matches!(outcome, editor_workspace::SaveOutcome::Saved { .. }) {
        emit_changed(&app);
    }
    Ok(outcome)
}

#[tauri::command]
pub fn recreate_container_content(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    content: String,
    window_label: Option<String>,
) -> AppResult<editor_workspace::SaveOutcome> {
    let app_data = app_data_dir(&app)?;
    let outcome = state.with_conn(&app, |conn| {
        editor_workspace::recreate_container_content(
            &app_data,
            conn,
            &container_id,
            &content,
            window_label.as_deref(),
        )
    })?;
    if matches!(outcome, editor_workspace::SaveOutcome::Saved { .. }) {
        emit_changed(&app);
    }
    Ok(outcome)
}

// ---------- Container history and activity (Editors upgrade E5) ----------

#[tauri::command]
pub fn list_container_versions(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
) -> AppResult<editor_workspace::ContainerVersionList> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        editor_workspace::list_container_versions(&app_data, conn, &container_id)
    })
}

#[tauri::command]
pub fn read_container_version(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    version_id: String,
) -> AppResult<String> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        editor_workspace::read_container_version(&app_data, conn, &container_id, &version_id)
    })
}

#[tauri::command]
pub fn restore_container_version(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    version_id: String,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
    window_label: Option<String>,
) -> AppResult<editor_workspace::SaveOutcome> {
    let app_data = app_data_dir(&app)?;
    let outcome = state.with_conn(&app, |conn| {
        editor_workspace::restore_container_version(
            &app_data,
            conn,
            &container_id,
            &version_id,
            expected_mtime,
            expected_size,
            window_label.as_deref(),
        )
    })?;
    if matches!(outcome, editor_workspace::SaveOutcome::Saved { .. }) {
        emit_changed(&app);
    }
    Ok(outcome)
}

#[tauri::command]
pub fn list_container_activity(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    limit: Option<i64>,
) -> AppResult<Vec<domain::ContainerActivity>> {
    state.with_conn(&app, |conn| {
        editor_workspace::list_container_activity(conn, &container_id, limit)
    })
}

// ---------- Editor settings (Editors upgrade E2) ----------

/// Per-kind editor settings stored in the existing `settings` table under
/// `editor.settings.<kind>`. Invalid stored JSON returns defaults with
/// `invalidStored = true`.
#[tauri::command]
pub fn get_editor_settings(
    state: State<'_, DbState>,
    app: AppHandle,
    kind: String,
) -> AppResult<editor_settings::EditorSettingsPayload> {
    state.with_conn(&app, |conn| settings::get_editor_settings(conn, &kind))
}

/// Validate and save one kind's editor settings. Invalid input is refused
/// with a Validation error and leaves the stored value unchanged.
#[tauri::command]
pub fn set_editor_settings(
    state: State<'_, DbState>,
    app: AppHandle,
    kind: String,
    settings: serde_json::Value,
) -> AppResult<editor_settings::EditorSettingsPayload> {
    let saved = state.with_conn(&app, |conn| {
        crate::core::settings::set_editor_settings(conn, &kind, &settings)
    })?;
    emit_changed(&app);
    Ok(saved)
}

// ---------- Container drafts (E3) ----------
// Drafts are file-only, per-window state under app data; they do not change
// the workspace or project files, so they do not emit workspace-changed.

#[tauri::command]
pub fn save_container_draft(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    window_label: String,
    content: String,
    base_mtime: Option<i64>,
    base_size: Option<i64>,
) -> AppResult<editor_store::ContainerDraft> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        editor_store::save_container_draft(
            &app_data,
            conn,
            &container_id,
            &window_label,
            &content,
            base_mtime,
            base_size,
        )
    })
}

#[tauri::command]
pub fn list_container_drafts(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
) -> AppResult<Vec<editor_store::ContainerDraft>> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        editor_store::list_container_drafts(&app_data, conn, &container_id)
    })
}

#[tauri::command]
pub fn read_container_draft(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    window_label: String,
) -> AppResult<editor_store::ContainerDraft> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        editor_store::read_container_draft(&app_data, conn, &container_id, &window_label)
    })
}

#[tauri::command]
pub fn discard_container_draft(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    window_label: String,
) -> AppResult<()> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        editor_store::discard_container_draft(&app_data, conn, &container_id, &window_label)
    })
}

#[tauri::command]
pub fn record_container_draft_recovered(
    state: State<'_, DbState>,
    app: AppHandle,
    container_id: String,
    window_label: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| {
        editor_store::record_draft_recovered(conn, &container_id, &window_label)
    })
}

// ---------- Research studio (Stage C) ----------

fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    DbState::cache_path(app)?
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| AppError::new(ErrorKind::Io, "app data dir has no parent folder"))
}

#[tauri::command]
pub fn list_note_infos(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<research_studio::NoteInfo>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::list_note_infos(conn, &project)
    })
}

#[tauri::command]
pub fn create_research_note(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    template_id: Option<String>,
) -> AppResult<research_studio::NoteInfo> {
    let created = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::create_research_note(
            conn,
            &project,
            &title,
            template_id.as_deref(),
        )
    })?;
    emit_changed(&app);
    Ok(created)
}

#[tauri::command]
pub fn read_note_content(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<research_studio::NoteContent> {
    state.with_conn(&app, |conn| research_studio::read_note_content(conn, &id))
}

#[tauri::command]
pub fn save_note_content(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    content: String,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
) -> AppResult<research_studio::NoteContent> {
    let app_data = app_data_dir(&app)?;
    let saved = state.with_conn(&app, |conn| {
        research_studio::save_note_content(
            conn,
            &id,
            &content,
            expected_mtime,
            expected_size,
            Some(&app_data),
        )
    })?;
    emit_changed(&app);
    Ok(saved)
}

#[tauri::command]
pub fn create_note_file(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    content: Option<String>,
) -> AppResult<research_studio::NoteContent> {
    let created = state.with_conn(&app, |conn| {
        research_studio::create_note_file(conn, &id, content.as_deref())
    })?;
    emit_changed(&app);
    Ok(created)
}

#[tauri::command]
pub fn update_note_title(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    title: String,
) -> AppResult<research_studio::NoteInfo> {
    let updated =
        state.with_conn(&app, |conn| research_studio::update_note_title(conn, &id, &title))?;
    emit_changed(&app);
    Ok(updated)
}

#[tauri::command]
pub fn rename_note_file(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<research_studio::NoteInfo> {
    let renamed =
        state.with_conn(&app, |conn| research_studio::rename_note_file(conn, &id))?;
    emit_changed(&app);
    Ok(renamed)
}

#[tauri::command]
pub fn delete_note(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<String>> {
    let trashed = state.with_conn(&app, |conn| research_studio::delete_note(conn, &id))?;
    emit_changed(&app);
    Ok(trashed)
}

#[tauri::command]
pub fn open_note_external(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| research_studio::open_note_external(conn, &id))
}

#[tauri::command]
pub fn list_note_templates() -> Vec<research_studio::NoteTemplate> {
    research_studio::list_note_templates().to_vec()
}

#[tauri::command]
pub fn list_entity_tags(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
) -> AppResult<Vec<Tag>> {
    state.with_conn(&app, |conn| {
        research_studio::list_entity_tags(conn, &entity_type, &entity_id)
    })
}

#[tauri::command]
pub fn set_entity_tags(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
    tags: Vec<String>,
) -> AppResult<Vec<Tag>> {
    let updated = state.with_conn(&app, |conn| {
        research_studio::set_entity_tags(conn, &entity_type, &entity_id, &tags)
    })?;
    emit_changed(&app);
    Ok(updated)
}

#[tauri::command]
pub fn list_project_tags(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Tag>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::list_project_tags(conn, &project)
    })
}

#[tauri::command]
pub fn create_research_source(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    authors: String,
    year: Option<i64>,
    source_type: String,
    url: String,
    doi: String,
    publisher: String,
    status: String,
) -> AppResult<ResearchSource> {
    let created = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::create_research_source(
            conn,
            &project,
            &title,
            &authors,
            year,
            &source_type,
            &url,
            &doi,
            &publisher,
            &status,
        )
    })?;
    emit_changed(&app);
    Ok(created)
}

#[tauri::command]
pub fn list_research_sources(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<ResearchSource>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::list_research_sources(conn, &project)
    })
}

#[tauri::command]
pub fn get_research_source(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<ResearchSource>> {
    state.with_conn(&app, |conn| repositories::get_research_source(conn, &id))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn update_research_source(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    title: String,
    authors: String,
    year: Option<i64>,
    source_type: String,
    url: String,
    doi: String,
    publisher: String,
    status: String,
) -> AppResult<ResearchSource> {
    let updated = state.with_conn(&app, |conn| {
        research_studio::update_research_source(
            conn,
            &id,
            &title,
            &authors,
            year,
            &source_type,
            &url,
            &doi,
            &publisher,
            &status,
        )
    })?;
    emit_changed(&app);
    Ok(updated)
}

#[tauri::command]
pub fn delete_research_source(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| research_studio::delete_research_source(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn get_research_checks(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<research_studio::ResearchChecks> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::get_research_checks(conn, &project)
    })
}

#[tauri::command]
pub fn search_research(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    query: String,
) -> AppResult<research_studio::ResearchSearchResult> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::search_research(conn, &project, &query)
    })
}

#[tauri::command]
pub fn save_note_draft(
    state: State<'_, DbState>,
    app: AppHandle,
    note_id: String,
    window_label: String,
    content: String,
    base_mtime: Option<i64>,
    base_size: Option<i64>,
) -> AppResult<research_studio::NoteDraft> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        research_studio::save_note_draft(
            &app_data,
            conn,
            &note_id,
            &window_label,
            &content,
            base_mtime,
            base_size,
        )
    })
}

#[tauri::command]
pub fn list_note_drafts(
    state: State<'_, DbState>,
    app: AppHandle,
    note_id: String,
) -> AppResult<Vec<research_studio::NoteDraft>> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        research_studio::list_note_drafts(&app_data, conn, &note_id)
    })
}

#[tauri::command]
pub fn discard_note_draft(
    state: State<'_, DbState>,
    app: AppHandle,
    note_id: String,
    window_label: String,
) -> AppResult<()> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |_conn| {
        research_studio::discard_note_draft(&app_data, &note_id, &window_label)
    })
}

// ---------- Build studio (Stage D) ----------

#[tauri::command]
pub fn create_build_repo(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    path: String,
    name: Option<String>,
) -> AppResult<crate::core::build::BuildRepo> {
    let repo = state.with_conn(&app, |conn| {
        build_service::create_build_repo(conn, &project_id, &path, name.as_deref().unwrap_or(""))
    })?;
    emit_changed(&app);
    Ok(repo)
}

#[tauri::command]
pub fn list_build_repos(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<crate::core::build::BuildRepo>> {
    state.with_conn(&app, |conn| build_service::list_build_repos(conn, &project_id))
}

#[tauri::command]
pub fn delete_build_repo(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| build_service::delete_build_repo(conn, &repo_id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn get_git_status(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
) -> AppResult<crate::core::build::GitStatus> {
    state.with_conn(&app, |conn| build_service::get_git_status(conn, &repo_id))
}

#[tauri::command]
pub fn get_vscode_status() -> AppResult<build_service::VsCodeStatus> {
    Ok(build_service::get_vscode_status())
}

#[tauri::command]
pub fn open_in_vscode(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: Option<String>,
    line: Option<i64>,
    task_id: Option<String>,
) -> AppResult<build_service::VsCodeOpenResult> {
    state.with_conn(&app, |conn| {
        build_service::open_in_vscode(
            conn,
            &repo_id,
            relative_path.as_deref(),
            line,
            task_id.as_deref(),
        )
    })
}

#[tauri::command]
pub fn create_dev_command(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    repo_id: String,
    name: String,
    command: String,
    working_dir: String,
    timeout_seconds: Option<i64>,
) -> AppResult<crate::core::build::DevCommand> {
    let stored = state.with_conn(&app, |conn| {
        build_service::create_dev_command(
            conn,
            &project_id,
            &repo_id,
            &name,
            &command,
            &working_dir,
            timeout_seconds,
        )
    })?;
    emit_changed(&app);
    Ok(stored)
}

#[tauri::command]
pub fn list_dev_commands(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<crate::core::build::DevCommand>> {
    state.with_conn(&app, |conn| build_service::list_dev_commands(conn, &project_id))
}

#[tauri::command]
pub fn delete_dev_command(
    state: State<'_, DbState>,
    app: AppHandle,
    command_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| build_service::delete_dev_command(conn, &command_id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn run_dev_command(
    state: State<'_, DbState>,
    app: AppHandle,
    command_id: String,
) -> AppResult<build_service::DevCommandResult> {
    let result = state.with_conn(&app, |conn| build_service::run_dev_command(conn, &command_id))?;
    emit_changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn list_dev_command_runs(
    state: State<'_, DbState>,
    app: AppHandle,
    command_id: String,
    limit: Option<i64>,
) -> AppResult<Vec<crate::core::build::DevCommandRun>> {
    state.with_conn(&app, |conn| {
        build_service::list_dev_command_runs(conn, &command_id, limit)
    })
}

#[tauri::command]
pub fn link_commit_to_task(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    commit_hash: String,
    task_id: String,
    subject: Option<String>,
    matched_by: String,
) -> AppResult<build_service::CommitLinkInfo> {
    let rule = crate::core::build::MatchRule::parse(&matched_by)?;
    let info = state.with_conn(&app, |conn| {
        build_service::link_commit_to_task(
            conn,
            &repo_id,
            &commit_hash,
            &task_id,
            subject.as_deref().unwrap_or(""),
            rule,
        )
    })?;
    emit_changed(&app);
    Ok(info)
}

#[tauri::command]
pub fn list_commit_links(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
) -> AppResult<Vec<build_service::CommitLinkInfo>> {
    state.with_conn(&app, |conn| build_service::list_commit_links(conn, &repo_id))
}

#[tauri::command]
pub fn unlink_commit(
    state: State<'_, DbState>,
    app: AppHandle,
    link_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| build_service::unlink_commit(conn, &link_id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn suggest_commit_links(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    rule: String,
) -> AppResult<Vec<build_service::CommitSuggestionInfo>> {
    let parsed = crate::core::build::MatchRule::parse(&rule)?;
    state.with_conn(&app, |conn| build_service::suggest_commit_links(conn, &repo_id, parsed))
}

// ---------- Research upgrade (Tiers A/B/C) ----------

#[tauri::command]
pub fn list_note_versions(
    state: State<'_, DbState>,
    app: AppHandle,
    note_id: String,
) -> AppResult<Vec<research_studio::NoteVersionInfo>> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        research_studio::list_note_versions(&app_data, conn, &note_id)
    })
}

#[tauri::command]
pub fn read_note_version(
    state: State<'_, DbState>,
    app: AppHandle,
    note_id: String,
    version_id: String,
) -> AppResult<String> {
    let app_data = app_data_dir(&app)?;
    state.with_conn(&app, |conn| {
        research_studio::read_note_version(&app_data, conn, &note_id, &version_id)
    })
}

#[tauri::command]
pub fn restore_note_version(
    state: State<'_, DbState>,
    app: AppHandle,
    note_id: String,
    version_id: String,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
) -> AppResult<research_studio::NoteContent> {
    let app_data = app_data_dir(&app)?;
    let restored = state.with_conn(&app, |conn| {
        research_studio::restore_note_version(
            &app_data,
            conn,
            &note_id,
            &version_id,
            expected_mtime,
            expected_size,
        )
    })?;
    emit_changed(&app);
    Ok(restored)
}

#[tauri::command]
pub fn set_research_pinned(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
    pinned: bool,
) -> AppResult<()> {
    state.with_conn(&app, |conn| {
        research_studio::set_research_pinned(conn, &entity_type, &entity_id, pinned)
    })?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn list_research_pins(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<research_studio::ResearchRef>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::list_research_pins(conn, &project)
    })
}

#[tauri::command]
pub fn record_research_opened(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| {
        research_studio::record_research_opened(conn, &entity_type, &entity_id)
    })
}

#[tauri::command]
pub fn list_research_recent(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<research_studio::ResearchRef>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::list_research_recent(conn, &project, 10)
    })
}

#[tauri::command]
pub fn create_research_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    kind: String,
    name: String,
    filter_json: String,
) -> AppResult<crate::core::domain::ResearchSavedView> {
    let created = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::create_research_saved_view(conn, &project, &kind, &name, &filter_json)
    })?;
    emit_changed(&app);
    Ok(created)
}

#[tauri::command]
pub fn list_research_saved_views(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    kind: String,
) -> AppResult<Vec<crate::core::domain::ResearchSavedView>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::list_research_saved_views_svc(conn, &project, &kind)
    })
}

#[tauri::command]
pub fn delete_research_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| research_studio::delete_research_saved_view(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn list_deleted_research(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<serde_json::Value> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        let notes = repositories::list_deleted_notes(conn, &project.id)?;
        let sources = repositories::list_deleted_research_sources(conn, &project.id)?;
        Ok(serde_json::json!({ "notes": notes, "sources": sources }))
    })
}

#[tauri::command]
pub fn restore_research_note(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<research_studio::NoteInfo> {
    let restored =
        state.with_conn(&app, |conn| research_studio::restore_note_svc(conn, &id))?;
    emit_changed(&app);
    Ok(restored)
}

#[tauri::command]
pub fn restore_research_source(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<ResearchSource> {
    let restored =
        state.with_conn(&app, |conn| research_studio::restore_research_source_svc(conn, &id))?;
    emit_changed(&app);
    Ok(restored)
}

#[tauri::command]
pub fn set_research_source_status(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    status: String,
) -> AppResult<ResearchSource> {
    let updated = state.with_conn(&app, |conn| {
        research_studio::set_research_source_status(conn, &id, &status)
    })?;
    emit_changed(&app);
    Ok(updated)
}

// ---------- Build studio: issues (Stage D) ----------

#[tauri::command]
pub fn create_build_issue(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    repo_id: Option<String>,
    task_id: Option<String>,
    title: String,
    body: String,
    severity: String,
    environment: String,
) -> AppResult<build_service::BuildIssueInfo> {
    let parsed = crate::core::build::Severity::parse(&severity)?;
    let info = state.with_conn(&app, |conn| {
        build_service::create_build_issue(
            conn,
            &project_id,
            repo_id.as_deref(),
            task_id.as_deref(),
            &title,
            &body,
            parsed,
            &environment,
        )
    })?;
    emit_changed(&app);
    Ok(info)
}

#[tauri::command]
pub fn list_build_issues(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    status: Option<String>,
) -> AppResult<Vec<build_service::BuildIssueInfo>> {
    let parsed = match &status {
        Some(s) => Some(crate::core::build::IssueStatus::parse(s)?),
        None => None,
    };
    state.with_conn(&app, |conn| build_service::list_build_issues(conn, &project_id, parsed))
}

#[tauri::command]
pub fn set_build_issue_status(
    state: State<'_, DbState>,
    app: AppHandle,
    issue_id: String,
    status: String,
) -> AppResult<build_service::BuildIssueInfo> {
    let parsed = crate::core::build::IssueStatus::parse(&status)?;
    let info = state.with_conn(&app, |conn| {
        build_service::set_build_issue_status(conn, &issue_id, parsed)
    })?;
    emit_changed(&app);
    Ok(info)
}

#[tauri::command]
pub fn delete_build_issue(
    state: State<'_, DbState>,
    app: AppHandle,
    issue_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| build_service::delete_build_issue(conn, &issue_id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn delete_link(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| graph::delete_link(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn import_research_bibtex(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    content: String,
) -> AppResult<research_studio::BibImportReport> {
    let report = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::import_bibtex_content(conn, &project, &content)
    })?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn import_research_bibtex_file(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    source_path: String,
) -> AppResult<research_studio::BibImportReport> {
    let report = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::import_bibtex_file(conn, &project, &source_path)
    })?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn export_research_bibtex(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    dest_dir: String,
) -> AppResult<String> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::export_bibtex(conn, &project, &dest_dir)
    })
}

#[tauri::command]
pub fn merge_research_sources(
    state: State<'_, DbState>,
    app: AppHandle,
    keep_id: String,
    drop_id: String,
) -> AppResult<ResearchSource> {
    let merged = state.with_conn(&app, |conn| {
        research_studio::merge_research_sources(conn, &keep_id, &drop_id)
    })?;
    emit_changed(&app);
    Ok(merged)
}

// ---------- Build studio: releases (Stage D) ----------

#[tauri::command]
pub fn create_build_release(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    repo_id: Option<String>,
    version: String,
    notes: String,
    known_issues: String,
) -> AppResult<build_service::BuildReleaseInfo> {
    let info = state.with_conn(&app, |conn| {
        build_service::create_build_release(
            conn,
            &project_id,
            repo_id.as_deref(),
            &version,
            &notes,
            &known_issues,
        )
    })?;
    emit_changed(&app);
    Ok(info)
}

#[tauri::command]
pub fn list_build_releases(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<build_service::BuildReleaseInfo>> {
    state.with_conn(&app, |conn| build_service::list_build_releases(conn, &project_id))
}

#[tauri::command]
pub fn update_build_release(
    state: State<'_, DbState>,
    app: AppHandle,
    release_id: String,
    status: String,
    checks: Vec<crate::core::build::ReleaseCheck>,
) -> AppResult<build_service::BuildReleaseInfo> {
    let parsed = crate::core::build::ReleaseStatus::parse(&status)?;
    let info = state.with_conn(&app, |conn| {
        build_service::update_build_release(conn, &release_id, parsed, &checks)
    })?;
    emit_changed(&app);
    Ok(info)
}

#[tauri::command]
pub fn delete_build_release(
    state: State<'_, DbState>,
    app: AppHandle,
    release_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| build_service::delete_build_release(conn, &release_id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Build studio: snippets + environment notes (Stage D) ----------

#[tauri::command]
pub fn create_build_snippet(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    repo_id: Option<String>,
    title: String,
    language: String,
    code: String,
    source_ref: String,
) -> AppResult<crate::core::build::BuildSnippet> {
    let snippet = state.with_conn(&app, |conn| {
        build_service::create_build_snippet(
            conn,
            &project_id,
            repo_id.as_deref(),
            &title,
            &language,
            &code,
            &source_ref,
        )
    })?;
    emit_changed(&app);
    Ok(snippet)
}

#[tauri::command]
pub fn list_build_snippets(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<crate::core::build::BuildSnippet>> {
    state.with_conn(&app, |conn| build_service::list_build_snippets(conn, &project_id))
}

#[tauri::command]
pub fn delete_build_snippet(
    state: State<'_, DbState>,
    app: AppHandle,
    snippet_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| build_service::delete_build_snippet(conn, &snippet_id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn create_env_note(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    repo_id: Option<String>,
    title: String,
    body: String,
) -> AppResult<crate::core::build::EnvNote> {
    let note = state.with_conn(&app, |conn| {
        build_service::create_env_note(conn, &project_id, repo_id.as_deref(), &title, &body)
    })?;
    emit_changed(&app);
    Ok(note)
}

#[tauri::command]
pub fn list_env_notes(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<crate::core::build::EnvNote>> {
    state.with_conn(&app, |conn| build_service::list_env_notes(conn, &project_id))
}

#[tauri::command]
pub fn delete_env_note(
    state: State<'_, DbState>,
    app: AppHandle,
    note_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| build_service::delete_env_note(conn, &note_id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn list_project_links(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<crate::core::domain::ArtifactLink>> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::list_project_links(conn, &project)
    })
}

#[tauri::command]
pub fn create_research_note_from_content(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    content: String,
) -> AppResult<research_studio::NoteInfo> {
    let created = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::create_note_from_content(conn, &project, &title, &content)
    })?;
    emit_changed(&app);
    Ok(created)
}

#[tauri::command]
pub fn import_notes_from_folder(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    source_dir: String,
    dest_folder: String,
) -> AppResult<research_studio::FolderImportReport> {
    let report = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        research_studio::import_notes_from_folder(conn, &project, &source_dir, &dest_folder)
    })?;
    emit_changed(&app);
    Ok(report)
}

// ---------- Build studio: repo files / code surface (BN-1) ----------

#[tauri::command]
pub fn list_repo_files(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
) -> AppResult<build_service::RepoFileList> {
    state.with_conn(&app, |conn| build_service::list_repo_files(conn, &repo_id))
}

#[tauri::command]
pub fn read_repo_file(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: String,
) -> AppResult<build_service::RepoFileContent> {
    state.with_conn(&app, |conn| build_service::read_repo_file(conn, &repo_id, &relative_path))
}

#[tauri::command]
pub fn get_repo_file_info(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: String,
) -> AppResult<build_service::RepoFileInfo> {
    state.with_conn(&app, |conn| build_service::get_repo_file_info(conn, &repo_id, &relative_path))
}

#[tauri::command]
pub fn save_repo_file(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: String,
    content: String,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
) -> AppResult<build_service::RepoFileContent> {
    let saved = state.with_conn(&app, |conn| {
        build_service::save_repo_file(
            conn,
            &repo_id,
            &relative_path,
            &content,
            expected_mtime,
            expected_size,
        )
    })?;
    emit_changed(&app);
    Ok(saved)
}

#[tauri::command]
pub fn get_build_editor_settings(
    state: State<'_, DbState>,
    app: AppHandle,
) -> AppResult<build_service::BuildEditorSettings> {
    state.with_conn(&app, |conn| build_service::get_build_editor_settings(conn))
}

#[tauri::command]
pub fn set_build_editor_settings(
    state: State<'_, DbState>,
    app: AppHandle,
    word_wrap: bool,
    font_size: i64,
    tab_size: i64,
    auto_close: bool,
    format_on_save_command_id: Option<String>,
) -> AppResult<build_service::BuildEditorSettings> {
    let settings = build_service::BuildEditorSettings {
        word_wrap,
        font_size,
        tab_size,
        auto_close,
        format_on_save_command_id,
    };
    state.with_conn(&app, |conn| {
        build_service::set_build_editor_settings(conn, &settings)
    })
}

#[tauri::command]
pub fn get_build_repo(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
) -> AppResult<crate::core::build::BuildRepo> {
    state.with_conn(&app, |conn| build_service::get_build_repo(conn, &repo_id))
}

#[tauri::command]
pub fn get_repo_diff(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: Option<String>,
    staged: bool,
) -> AppResult<build_service::RepoDiff> {
    state.with_conn(&app, |conn| {
        build_service::get_repo_diff(conn, &repo_id, relative_path.as_deref(), staged)
    })
}

#[tauri::command]
pub fn get_repo_file_blame(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: String,
    max_lines: Option<i64>,
) -> AppResult<build_service::RepoFileBlame> {
    state.with_conn(&app, |conn| {
        build_service::get_repo_file_blame(conn, &repo_id, &relative_path, max_lines)
    })
}

#[tauri::command]
pub fn search_repo_files(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    query: String,
    whole_word: bool,
    case_sensitive: bool,
    limit: Option<usize>,
) -> AppResult<build_service::RepoSearchResult> {
    state.with_conn(&app, |conn| {
        build_service::search_repo_files(conn, &repo_id, &query, whole_word, case_sensitive, limit)
    })
}

#[tauri::command]
pub fn start_dev_run(
    state: State<'_, DbState>,
    app: AppHandle,
    command_id: String,
) -> AppResult<build_service::DevRunSnapshot> {
    let snap = state.with_conn(&app, |conn| build_service::start_dev_run(conn, &command_id))?;
    if snap.run_id.is_some() {
        emit_changed(&app);
    }
    Ok(snap)
}

#[tauri::command]
pub fn get_dev_run(
    state: State<'_, DbState>,
    app: AppHandle,
    job_id: String,
) -> AppResult<build_service::DevRunSnapshot> {
    let (snap, persisted) =
        state.with_conn(&app, |conn| build_service::get_dev_run(conn, &job_id))?;
    if persisted {
        emit_changed(&app);
    }
    Ok(snap)
}

#[tauri::command]
pub fn cancel_dev_run(
    state: State<'_, DbState>,
    app: AppHandle,
    job_id: String,
) -> AppResult<build_service::DevRunSnapshot> {
    let (snap, persisted) =
        state.with_conn(&app, |conn| build_service::cancel_dev_run(conn, &job_id))?;
    if persisted {
        emit_changed(&app);
    }
    Ok(snap)
}

// ---------- Build studio AI chat (BN-9, Stage E controls) ----------

#[tauri::command]
pub fn get_ai_config(
    state: State<'_, DbState>,
    app: AppHandle,
) -> AppResult<crate::core::build_ai::AiConfigInfo> {
    state.with_conn(&app, crate::core::build_ai::get_ai_config)
}

#[tauri::command]
pub fn set_ai_config(
    state: State<'_, DbState>,
    app: AppHandle,
    enabled: bool,
    base_url: String,
    model: String,
) -> AppResult<crate::core::build_ai::AiConfigInfo> {
    let saved = state.with_conn(&app, |conn| {
        crate::core::build_ai::set_ai_config(conn, enabled, &base_url, &model)
    })?;
    emit_changed(&app);
    Ok(saved)
}

#[tauri::command]
pub fn set_ai_api_key(api_key: String) -> AppResult<bool> {
    crate::core::build_ai::set_ai_api_key(&api_key)
}

#[tauri::command]
pub fn clear_ai_api_key() -> AppResult<bool> {
    crate::core::build_ai::clear_ai_api_key()
}

#[tauri::command]
pub fn ai_key_status() -> AppResult<bool> {
    crate::core::build_ai::ai_key_status()
}

#[tauri::command]
pub fn create_ai_session(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
) -> AppResult<crate::core::build::AiChatSession> {
    let session = state.with_conn(&app, |conn| {
        crate::core::build_ai::create_ai_session(conn, &project_id, &title)
    })?;
    emit_changed(&app);
    Ok(session)
}

#[tauri::command]
pub fn list_ai_sessions(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<crate::core::build::AiChatSession>> {
    state.with_conn(&app, |conn| {
        crate::core::build_ai::list_ai_sessions(conn, &project_id)
    })
}

#[tauri::command]
pub fn delete_ai_session(
    state: State<'_, DbState>,
    app: AppHandle,
    session_id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| {
        crate::core::build_ai::delete_ai_session(conn, &session_id)
    })?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn list_ai_messages(
    state: State<'_, DbState>,
    app: AppHandle,
    session_id: String,
) -> AppResult<Vec<crate::core::build::AiChatMessage>> {
    state.with_conn(&app, |conn| {
        crate::core::build_ai::list_ai_messages(conn, &session_id)
    })
}

#[tauri::command]
pub fn list_ai_audit(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    limit: Option<i64>,
) -> AppResult<Vec<crate::core::build::AiAuditEntry>> {
    state.with_conn(&app, |conn| {
        crate::core::build_ai::list_ai_audit(conn, &project_id, limit)
    })
}

#[tauri::command]
pub fn send_ai_message(
    state: State<'_, DbState>,
    app: AppHandle,
    session_id: String,
    prompt: String,
    attachments: Vec<crate::core::build::AiAttachmentInput>,
) -> AppResult<crate::core::build_ai::AiSendResult> {
    let result = state.with_conn(&app, |conn| {
        crate::core::build_ai::send_ai_message(conn, &session_id, &prompt, &attachments)
    })?;
    emit_changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn create_repo_file(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: String,
    content: Option<String>,
) -> AppResult<crate::core::build_service::RepoFileContent> {
    let file = state.with_conn(&app, |conn| {
        crate::core::build_service::create_repo_file(
            conn,
            &repo_id,
            &relative_path,
            content.as_deref().unwrap_or(""),
        )
    })?;
    emit_changed(&app);
    Ok(file)
}

#[tauri::command]
pub fn create_repo_dir(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: String,
) -> AppResult<String> {
    let path = state.with_conn(&app, |conn| {
        crate::core::build_service::create_repo_dir(conn, &repo_id, &relative_path)
    })?;
    emit_changed(&app);
    Ok(path)
}

#[tauri::command]
pub fn rename_repo_path(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    from_path: String,
    to_path: String,
) -> AppResult<String> {
    let path = state.with_conn(&app, |conn| {
        crate::core::build_service::rename_repo_path(conn, &repo_id, &from_path, &to_path)
    })?;
    emit_changed(&app);
    Ok(path)
}

#[tauri::command]
pub fn trash_repo_path(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    relative_path: String,
) -> AppResult<String> {
    let dest = state.with_conn(&app, |conn| {
        crate::core::build_service::trash_repo_path(conn, &repo_id, &relative_path)
    })?;
    emit_changed(&app);
    Ok(dest)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn preview_replace_in_repo(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    query: String,
    replacement: String,
    whole_word: Option<bool>,
    case_sensitive: Option<bool>,
    path_filter: Option<String>,
    max_files: Option<usize>,
) -> AppResult<crate::core::build_service::RepoReplacePreview> {
    state.with_conn(&app, |conn| {
        crate::core::build_service::preview_replace_in_repo(
            conn,
            &repo_id,
            &query,
            &replacement,
            whole_word.unwrap_or(false),
            case_sensitive.unwrap_or(true),
            path_filter.as_deref(),
            max_files,
        )
    })
}

#[tauri::command]
pub fn apply_replace_in_repo(
    state: State<'_, DbState>,
    app: AppHandle,
    repo_id: String,
    query: String,
    replacement: String,
    whole_word: Option<bool>,
    case_sensitive: Option<bool>,
    targets: Vec<crate::core::build_service::RepoReplaceTarget>,
) -> AppResult<crate::core::build_service::RepoReplaceApplyResult> {
    let res = state.with_conn(&app, |conn| {
        crate::core::build_service::apply_replace_in_repo(
            conn,
            &repo_id,
            &query,
            &replacement,
            whole_word.unwrap_or(false),
            case_sensitive.unwrap_or(true),
            &targets,
        )
    })?;
    emit_changed(&app);
    Ok(res)
}

#[tauri::command]
pub fn watch_build_repo(
    db: State<'_, DbState>,
    watch: State<'_, crate::core::build_watch::BuildWatchState>,
    app: AppHandle,
    repo_id: String,
) -> AppResult<()> {
    let repo = db.with_conn(&app, |conn| {
        crate::core::build_service::get_build_repo(conn, &repo_id)
    })?;
    let emit_app = app.clone();
    watch.watch(&repo.id, std::path::Path::new(&repo.path), move |ev| {
        let _ = emit_app.emit(crate::core::build_watch::BUILD_REPO_CHANGED_EVENT, ev);
    })
}

#[tauri::command]
pub fn unwatch_build_repo(
    watch: State<'_, crate::core::build_watch::BuildWatchState>,
    repo_id: String,
) -> AppResult<()> {
    watch.unwatch(&repo_id);
    Ok(())
}

// ---------- Build Studio LSP client (BI-4) ----------

fn lsp_emit(app: AppHandle) -> Box<dyn Fn(crate::core::build_lsp::LspDiagnosticEvent) + Send + Sync + 'static> {
    Box::new(move |ev: crate::core::build_lsp::LspDiagnosticEvent| {
        let _ = app.emit(crate::core::build_lsp::BUILD_LSP_DIAGNOSTICS_EVENT, ev);
    })
}

fn lsp_repo_root(db: &State<'_, DbState>, app: &AppHandle, repo_id: &str) -> AppResult<PathBuf> {
    let repo = db.with_conn(app, |conn| {
        crate::core::build_service::get_build_repo(conn, repo_id)
    })?;
    Ok(PathBuf::from(repo.path))
}

#[tauri::command]
pub fn lsp_status(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
) -> AppResult<crate::core::build_lsp::LspStatus> {
    lsp.set_emit(lsp_emit(app.clone()));
    let _root = lsp_repo_root(&db, &app, &repo_id)?;
    let server = lsp.server(&repo_id, &language);
    let server_command = crate::core::build_lsp::language_server_command(&language)
        .unwrap_or_default();
    Ok(crate::core::build_lsp::LspStatus {
        repo_id,
        language,
        running: server.is_some(),
        server_command,
    })
}

#[tauri::command]
pub fn lsp_open_doc(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    version: i32,
    text: String,
) -> AppResult<crate::core::build_lsp::LspDocInfo> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    server.send_notification(
        "textDocument/didOpen",
        crate::core::build_lsp::did_open_params(&uri, &language, version, &text),
    )?;
    Ok(crate::core::build_lsp::LspDocInfo { uri })
}

#[tauri::command]
pub fn lsp_change_doc(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    version: i32,
    text: String,
) -> AppResult<()> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    let changes = vec![serde_json::json!({ "text": text })];
    server.send_notification(
        "textDocument/didChange",
        crate::core::build_lsp::did_change_params(&uri, version, &changes),
    )?;
    Ok(())
}

#[tauri::command]
pub fn lsp_save_doc(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    _version: i32,
) -> AppResult<()> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    server.send_notification(
        "textDocument/didSave",
        crate::core::build_lsp::did_save_params(&uri),
    )?;
    Ok(())
}

#[tauri::command]
pub fn lsp_close_doc(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
) -> AppResult<()> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    server.send_notification(
        "textDocument/didClose",
        crate::core::build_lsp::did_close_params(&uri),
    )?;
    Ok(())
}

#[tauri::command]
pub fn lsp_definition(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> AppResult<Value> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    server.send_request(
        "textDocument/definition",
        crate::core::build_lsp::position_params(&uri, line, character),
    )
}

#[tauri::command]
pub fn lsp_references(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> AppResult<Value> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    let params = serde_json::json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": character },
        "context": { "includeDeclaration": false }
    });
    server.send_request("textDocument/references", params)
}

#[tauri::command]
pub fn lsp_hover(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> AppResult<Value> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    server.send_request(
        "textDocument/hover",
        crate::core::build_lsp::position_params(&uri, line, character),
    )
}

#[tauri::command]
pub fn lsp_completion(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> AppResult<Value> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    let params = serde_json::json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": character },
        "context": { "triggerKind": 1 }
    });
    server.send_request("textDocument/completion", params)
}

#[tauri::command]
pub fn lsp_rename_preview(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    line: u32,
    character: u32,
    new_name: String,
) -> AppResult<crate::core::build_lsp::LspRenamePreview> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    let edit = server.send_request(
        "textDocument/rename",
        crate::core::build_lsp::rename_params(&uri, line, character, &new_name),
    )?;
    let changes = crate::core::build_lsp::normalize_workspace_edit(&root, &edit)?;
    Ok(crate::core::build_lsp::LspRenamePreview { changes })
}

#[tauri::command]
pub fn lsp_apply_workspace_edit(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    _language: String,
    edit: Value,
) -> AppResult<crate::core::build_lsp::LspApplyResult> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let changes = crate::core::build_lsp::normalize_workspace_edit(&root, &edit)?;
    Ok(crate::core::build_lsp::LspApplyResult {
        changes_applied: changes.len(),
    })
}

#[tauri::command]
pub fn lsp_code_actions(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
    relative_path: String,
    start_line: u32,
    start_char: u32,
    end_line: u32,
    end_char: u32,
) -> AppResult<Value> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    let server = lsp.ensure_server(&repo_id, &language, &root)?;
    let uri = crate::core::build_lsp::repo_path_to_uri(&root, &relative_path)?;
    server.send_request(
        "textDocument/codeAction",
        crate::core::build_lsp::code_action_params(&uri, start_line, start_char, end_line, end_char),
    )
}

#[tauri::command]
pub fn lsp_restart(
    db: State<'_, DbState>,
    lsp: State<'_, crate::core::build_lsp::LspState>,
    app: AppHandle,
    repo_id: String,
    language: String,
) -> AppResult<()> {
    let root = lsp_repo_root(&db, &app, &repo_id)?;
    lsp.set_emit(lsp_emit(app.clone()));
    lsp.shutdown(&repo_id, &language)?;
    let _ = lsp.ensure_server(&repo_id, &language, &root)?;
    Ok(())
}
