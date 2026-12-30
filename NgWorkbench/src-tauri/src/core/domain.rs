//! Pure domain entities and rules (P-02 / D-030). No Tauri, no I/O — unit
//! testable. UUIDv7 TEXT ids, INTEGER unix-ms UTC timestamps, soft-delete via
//! deleted_at, per-entity revision for sync base-revision checks (D-018).

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorKind};

/// Time-ordered UUIDv7 identifier stored as TEXT (P-04 / D-027 / D-030).
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Current UTC time as unix milliseconds (P-04 / D-030).
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock before unix epoch")
        .as_millis() as i64
}

fn require_non_empty(field: &str, value: &str) -> AppResult<()> {
    if value.trim().is_empty() {
        Err(AppError::new(
            ErrorKind::Validation,
            format!("{field} must not be empty"),
        ))
    } else {
        Ok(())
    }
}

/// Relative POSIX path under a project root: no absolute prefix, no traversal.
pub fn validate_relative_path(path: &str) -> AppResult<()> {
    require_non_empty("relative_path", path)?;
    if path.starts_with('/') {
        return Err(AppError::new(
            ErrorKind::Validation,
            "relative_path must not be absolute",
        ));
    }
    if path.split('/').any(|c| c == "..") {
        return Err(AppError::new(
            ErrorKind::Validation,
            "relative_path must not traverse outside the project root",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Todo,
    InProgress,
    Done,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskStatus::Todo => "todo",
            TaskStatus::InProgress => "in_progress",
            TaskStatus::Done => "done",
            TaskStatus::Cancelled => "cancelled",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "todo" => Ok(TaskStatus::Todo),
            "in_progress" => Ok(TaskStatus::InProgress),
            "done" => Ok(TaskStatus::Done),
            "cancelled" => Ok(TaskStatus::Cancelled),
            _ => Err(AppError::new(
                ErrorKind::Validation,
                format!("unknown task status: {s}"),
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    pub fn as_str(self) -> &'static str {
        match self {
            Priority::Low => "low",
            Priority::Medium => "medium",
            Priority::High => "high",
            Priority::Urgent => "urgent",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "low" => Ok(Priority::Low),
            "medium" => Ok(Priority::Medium),
            "high" => Ok(Priority::High),
            "urgent" => Ok(Priority::Urgent),
            _ => Err(AppError::new(
                ErrorKind::Validation,
                format!("unknown priority: {s}"),
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub description: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Project {
    pub fn new(name: &str, root_path: &str) -> AppResult<Self> {
        require_non_empty("project name", name)?;
        require_non_empty("project root_path", root_path)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            name: name.trim().to_string(),
            root_path: root_path.to_string(),
            description: String::new(),
            position: 0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("project name", &self.name)?;
        require_non_empty("project root_path", &self.root_path)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub parent_task_id: Option<String>,
    pub title: String,
    pub status: TaskStatus,
    pub priority: Priority,
    pub estimate_minutes: Option<i64>,
    pub position: i64,
    pub start_date: Option<i64>,
    pub due_date: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Task {
    pub fn new(project_id: &str, title: &str) -> AppResult<Self> {
        require_non_empty("task project_id", project_id)?;
        require_non_empty("task title", title)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            parent_task_id: None,
            title: title.trim().to_string(),
            status: TaskStatus::Todo,
            priority: Priority::Medium,
            estimate_minutes: None,
            position: 0,
            start_date: None,
            due_date: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("task project_id", &self.project_id)?;
        require_non_empty("task title", &self.title)?;
        if let Some(e) = self.estimate_minutes {
            if e < 0 {
                return Err(AppError::new(
                    ErrorKind::Validation,
                    "estimate_minutes must be >= 0",
                ));
            }
        }
        Ok(())
    }
}

/// Note metadata only — authored content is a Markdown file in the project
/// folder (D-015); the DB never holds the sole copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub relative_path: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Note {
    pub fn new(project_id: &str, title: &str, relative_path: &str) -> AppResult<Self> {
        require_non_empty("note project_id", project_id)?;
        require_non_empty("note title", title)?;
        validate_relative_path(relative_path)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            title: title.trim().to_string(),
            relative_path: relative_path.to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("note project_id", &self.project_id)?;
        require_non_empty("note title", &self.title)?;
        validate_relative_path(&self.relative_path)
    }
}

/// Typed artifact-graph edge (D-016): links any two items across studios.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtifactLink {
    pub id: String,
    pub source_id: String,
    pub source_type: String,
    pub target_id: String,
    pub target_type: String,
    pub relation: String,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl ArtifactLink {
    pub fn new(
        source_id: &str,
        source_type: &str,
        target_id: &str,
        target_type: &str,
        relation: &str,
    ) -> AppResult<Self> {
        require_non_empty("source_id", source_id)?;
        require_non_empty("source_type", source_type)?;
        require_non_empty("target_id", target_id)?;
        require_non_empty("target_type", target_type)?;
        require_non_empty("relation", relation)?;
        Ok(Self {
            id: new_id(),
            source_id: source_id.to_string(),
            source_type: source_type.to_string(),
            target_id: target_id.to_string(),
            target_type: target_type.to_string(),
            relation: relation.trim().to_string(),
            created_at: now_ms(),
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("source_id", &self.source_id)?;
        require_non_empty("source_type", &self.source_type)?;
        require_non_empty("target_id", &self.target_id)?;
        require_non_empty("target_type", &self.target_type)?;
        require_non_empty("relation", &self.relation)
    }
}

/// A registered project file (Phase 5): metadata + relative path only. The
/// file bytes stay in the user-owned project folder (D-011); `content_hash`
/// is NULL in Phase 5 — change detection is size+mtime (D-034).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRef {
    pub id: String,
    pub project_id: String,
    pub relative_path: String,
    pub name: String,
    pub size_bytes: Option<i64>,
    pub mtime: Option<i64>,
    pub content_hash: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl FileRef {
    pub fn new(
        project_id: &str,
        relative_path: &str,
        name: &str,
        size_bytes: Option<i64>,
        mtime: Option<i64>,
    ) -> AppResult<Self> {
        require_non_empty("file_ref project_id", project_id)?;
        require_non_empty("file_ref name", name)?;
        validate_relative_path(relative_path)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            relative_path: relative_path.to_string(),
            name: name.trim().to_string(),
            size_bytes,
            mtime,
            content_hash: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("file_ref project_id", &self.project_id)?;
        require_non_empty("file_ref name", &self.name)?;
        validate_relative_path(&self.relative_path)
    }
}

/// A dated project milestone (D-011 / Stage A).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Milestone {
    pub id: String,
    pub project_id: String,
    pub phase_id: Option<String>,
    pub name: String,
    pub due_date: Option<i64>,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Milestone {
    pub fn new(project_id: &str, name: &str) -> AppResult<Self> {
        require_non_empty("milestone project_id", project_id)?;
        require_non_empty("milestone name", name)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            phase_id: None,
            name: name.trim().to_string(),
            due_date: None,
            position: 0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("milestone project_id", &self.project_id)?;
        require_non_empty("milestone name", &self.name)?;
        Ok(())
    }
}

/// A project phase (stage) grouping milestones and tasks (D-011 / Stage A).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Phase {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Phase {
    pub fn new(project_id: &str, name: &str) -> AppResult<Self> {
        require_non_empty("phase project_id", project_id)?;
        require_non_empty("phase name", name)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            name: name.trim().to_string(),
            position: 0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("phase project_id", &self.project_id)?;
        require_non_empty("phase name", &self.name)?;
        Ok(())
    }
}

/// A blocking task dependency (D-011 / Stage A): `depends_on_task_id` must be
/// complete before `task_id` can proceed. `kind` describes the dependency
/// rule (default `finish_to_start`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskDependency {
    pub id: String,
    pub task_id: String,
    pub depends_on_task_id: String,
    pub kind: String,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl TaskDependency {
    pub fn new(task_id: &str, depends_on_task_id: &str) -> AppResult<Self> {
        require_non_empty("dependency task_id", task_id)?;
        require_non_empty("dependency depends_on_task_id", depends_on_task_id)?;
        if task_id == depends_on_task_id {
            return Err(AppError::new(
                ErrorKind::Validation,
                "a task cannot depend on itself",
            ));
        }
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            task_id: task_id.to_string(),
            depends_on_task_id: depends_on_task_id.to_string(),
            kind: "finish_to_start".to_string(),
            created_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("dependency task_id", &self.task_id)?;
        require_non_empty("dependency depends_on_task_id", &self.depends_on_task_id)?;
        if self.task_id == self.depends_on_task_id {
            return Err(AppError::new(
                ErrorKind::Validation,
                "a task cannot depend on itself",
            ));
        }
        Ok(())
    }
}

/// A time entry recording time spent on a task/project (D-011 / Stage A).
/// `start_ts` is when tracking began; `end_ts` is `None` while the timer runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeEntry {
    pub id: String,
    pub project_id: String,
    pub task_id: Option<String>,
    pub start_ts: i64,
    pub end_ts: Option<i64>,
    pub comment: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl TimeEntry {
    pub fn start(project_id: &str, task_id: Option<String>, comment: &str) -> AppResult<Self> {
        require_non_empty("time entry project_id", project_id)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            task_id,
            start_ts: now,
            end_ts: None,
            comment: comment.trim().to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn stop(mut self) -> Self {
        let now = now_ms();
        self.end_ts = Some(now);
        self.updated_at = now;
        self.revision += 1;
        self
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("time entry project_id", &self.project_id)?;
        if let Some(end) = self.end_ts {
            if end < self.start_ts {
                return Err(AppError::new(
                    ErrorKind::Validation,
                    "end_ts must be >= start_ts",
                ));
            }
        }
        Ok(())
    }
}

/// A recorded decision for a project (D-011 / Stage A).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub body: String,
    pub decided_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Decision {
    pub fn new(project_id: &str, title: &str, body: &str) -> AppResult<Self> {
        require_non_empty("decision project_id", project_id)?;
        require_non_empty("decision title", title)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            title: title.trim().to_string(),
            body: body.trim().to_string(),
            decided_at: Some(now),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("decision project_id", &self.project_id)?;
        require_non_empty("decision title", &self.title)?;
        Ok(())
    }
}

/// A custom saved task view with filter criteria (Stage A).
/// `filter_json` stores JSON: {status?, priority?, phase_id?, sort_by?, sort_order?}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedView {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub filter_json: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl SavedView {
    pub fn new(project_id: &str, name: &str, filter_json: &str) -> AppResult<Self> {
        require_non_empty("saved view project_id", project_id)?;
        require_non_empty("saved view name", name)?;
        require_non_empty("saved view filter_json", filter_json)?;
        // Validate JSON is parseable
        serde_json::from_str::<serde_json::Value>(filter_json).map_err(|e| {
            AppError::new(ErrorKind::Validation, format!("invalid filter JSON: {e}"))
        })?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            name: name.trim().to_string(),
            filter_json: filter_json.to_string(),
            position: 0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("saved view project_id", &self.project_id)?;
        require_non_empty("saved view name", &self.name)?;
        require_non_empty("saved view filter_json", &self.filter_json)?;
        serde_json::from_str::<serde_json::Value>(&self.filter_json).map_err(|e| {
            AppError::new(ErrorKind::Validation, format!("invalid filter JSON: {e}"))
        })?;
        Ok(())
    }
}