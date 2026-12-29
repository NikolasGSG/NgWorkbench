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