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

/// Repeat-rule frequency for recurring tasks (Stage A).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceFreq {
    Daily,
    Weekly,
    Monthly,
}

impl RecurrenceFreq {
    pub fn as_str(self) -> &'static str {
        match self {
            RecurrenceFreq::Daily => "daily",
            RecurrenceFreq::Weekly => "weekly",
            RecurrenceFreq::Monthly => "monthly",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "daily" => Ok(RecurrenceFreq::Daily),
            "weekly" => Ok(RecurrenceFreq::Weekly),
            "monthly" => Ok(RecurrenceFreq::Monthly),
            _ => Err(AppError::new(
                ErrorKind::Validation,
                format!("unknown recurrence frequency: {s}"),
            )),
        }
    }
}

/// Longest accepted repeat interval in periods (Stage A).
pub const MAX_RECURRENCE_INTERVAL: i64 = 365;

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
    /// Repeat rule (Stage A): `None` means the task does not repeat.
    pub recurrence_freq: Option<RecurrenceFreq>,
    pub recurrence_interval: i64,
    pub recurrence_until: Option<i64>,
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
            recurrence_freq: None,
            recurrence_interval: 1,
            recurrence_until: None,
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
        if !(1..=MAX_RECURRENCE_INTERVAL).contains(&self.recurrence_interval) {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("recurrence_interval must be between 1 and {MAX_RECURRENCE_INTERVAL}"),
            ));
        }
        if self.recurrence_freq.is_none()
            && (self.recurrence_interval != 1 || self.recurrence_until.is_some())
        {
            return Err(AppError::new(
                ErrorKind::Validation,
                "recurrence_interval and recurrence_until require a recurrence frequency",
            ));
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

/// A Create studio container (Stage B): metadata row for one file-backed
/// document, slide deck, spreadsheet, or canvas. Authored bytes live in the
/// project folder at `relative_path`; this row is metadata plus that path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub title: String,
    pub relative_path: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Container {
    pub fn new(project_id: &str, kind: &str, title: &str, relative_path: &str) -> AppResult<Self> {
        require_non_empty("container project_id", project_id)?;
        crate::core::containers::ContainerKind::parse(kind)?;
        let title_trimmed = title.trim();
        require_non_empty("container title", title_trimmed)?;
        if title_trimmed.chars().count() > crate::core::containers::MAX_TITLE_CHARS {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!(
                    "container title is too long (max {} characters)",
                    crate::core::containers::MAX_TITLE_CHARS
                ),
            ));
        }
        validate_relative_path(relative_path)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            kind: kind.to_string(),
            title: title_trimmed.to_string(),
            relative_path: relative_path.to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("container project_id", &self.project_id)?;
        crate::core::containers::ContainerKind::parse(&self.kind)?;
        let title_trimmed = self.title.trim();
        require_non_empty("container title", title_trimmed)?;
        if title_trimmed.chars().count() > crate::core::containers::MAX_TITLE_CHARS {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!(
                    "container title is too long (max {} characters)",
                    crate::core::containers::MAX_TITLE_CHARS
                ),
            ));
        }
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

/// A research source (Research studio): bibliographic metadata in the DB;
/// excerpts and reading notes live in the linked Markdown note file
/// (`reading_note_id`), never only in this row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResearchSource {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub authors: String,
    pub year: Option<i64>,
    pub source_type: String,
    pub url: String,
    pub doi: String,
    pub publisher: String,
    pub status: String,
    pub reading_note_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl ResearchSource {
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("source project_id", &self.project_id)?;
        require_non_empty("source title", &self.title)?;
        crate::core::research::validate_source_type(&self.source_type)?;
        crate::core::research::validate_source_status(&self.status)?;
        crate::core::research::validate_year(self.year)?;
        Ok(())
    }
}

/// One editor activity row for a container (E3). Draft lifecycle rows landed
/// in E3; save, external, and version rows in E4/E5. Serializes camelCase for
/// the wire. `actor` is one of app, external, or system (also enforced by a
/// table CHECK).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerActivity {
    pub id: String,
    pub container_id: String,
    pub project_id: String,
    pub kind: String,
    pub actor: String,
    pub detail: String,
    pub version_id: Option<String>,
    pub window_label: Option<String>,
    pub created_at: i64,
}

impl ContainerActivity {
    pub fn new(
        container_id: &str,
        project_id: &str,
        kind: &str,
        actor: &str,
        detail: &str,
        version_id: Option<&str>,
        window_label: Option<&str>,
    ) -> AppResult<Self> {
        require_non_empty("activity container_id", container_id)?;
        require_non_empty("activity project_id", project_id)?;
        require_non_empty("activity kind", kind)?;
        if !matches!(actor, "app" | "external" | "system") {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("activity actor is not valid: {actor}"),
            ));
        }
        Ok(Self {
            id: new_id(),
            container_id: container_id.to_string(),
            project_id: project_id.to_string(),
            kind: kind.to_string(),
            actor: actor.to_string(),
            detail: detail.to_string(),
            version_id: version_id.map(str::to_string),
            window_label: window_label.map(str::to_string),
            created_at: now_ms(),
        })
    }
}

/// A tag name (Research studio). Tags are global rows; `tagging` links them
/// to entities (notes, sources) by (entity_type, entity_id).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Tag {
    pub fn new(name: &str) -> AppResult<Self> {
        let name = crate::core::research::validate_tag_name(name)?;
        Ok(Self {
            id: new_id(),
            name,
            created_at: now_ms(),
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        crate::core::research::validate_tag_name(&self.name)?;
        Ok(())
    }
}

/// A saved Research filter view (kind: notes|sources; filter_json shape is
/// owned by the frontend format helpers and validated again on apply).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResearchSavedView {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub name: String,
    pub filter_json: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl ResearchSavedView {
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("research saved view project_id", &self.project_id)?;
        require_non_empty("research saved view name", &self.name)?;
        if self.kind != "notes" && self.kind != "sources" {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("unknown research saved view kind: {}", self.kind),
            ));
        }
        serde_json::from_str::<serde_json::Value>(&self.filter_json).map_err(|e| {
            AppError::new(
                ErrorKind::Validation,
                format!("invalid filter JSON: {e}"),
            )
        })?;
        Ok(())
    }
}