//! Build studio pure rules (Stage D, FULL-APP-PLAN §2.4): repository links,
//! Git status/log parsing, VS Code argv building, dev-command tokenizing,
//! commit-to-task matching, and the issue/release/snippet record types with
//! their validation. No Tauri and no I/O — `build_service` loads rows from
//! repositories, runs the fixed-argv subprocesses, and applies these rules.

use serde::{Deserialize, Serialize};

use crate::core::domain::{new_id, now_ms};
use crate::error::{AppError, AppResult, ErrorKind};

/// Maximum characters in a title/name field (after trimming).
pub const MAX_TITLE_CHARS: usize = 120;
/// Maximum characters in a free-text body field (details, notes, environment).
pub const MAX_TEXT_CHARS: usize = 8192;
/// Maximum characters in a snippet's code.
pub const MAX_CODE_CHARS: usize = 32768;
/// Maximum characters in a repository absolute path.
pub const MAX_REPO_PATH_CHARS: usize = 1024;
/// Maximum characters in a version label.
pub const MAX_VERSION_CHARS: usize = 64;
/// Maximum release checks per release.
pub const MAX_RELEASE_CHECKS: usize = 50;
/// Maximum characters in one release-check label.
pub const MAX_CHECK_LABEL_CHARS: usize = 200;
/// Maximum characters in a stored dev-command string.
pub const MAX_COMMAND_CHARS: usize = 2000;
/// Maximum argv tokens in a dev command.
pub const MAX_COMMAND_TOKENS: usize = 32;
/// Maximum characters in one argv token.
pub const MAX_TOKEN_CHARS: usize = 512;
/// Default dev-command timeout in seconds.
pub const DEFAULT_TIMEOUT_SECONDS: i64 = 120;
/// Accepted dev-command timeout range in seconds.
pub const MIN_TIMEOUT_SECONDS: i64 = 1;
pub const MAX_TIMEOUT_SECONDS: i64 = 600;
/// Characters kept in a stored dev-command run output.
pub const MAX_STORED_OUTPUT_CHARS: usize = 65536;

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

fn validation(message: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Validation, message)
}

fn check_max_chars(field: &str, value: &str, max: usize) -> AppResult<()> {
    if value.chars().count() > max {
        return Err(validation(format!(
            "{field} is too long (max {max} characters)"
        )));
    }
    Ok(())
}

fn check_title(field: &str, value: &str) -> AppResult<()> {
    require_non_empty(field, value)?;
    check_max_chars(field, value.trim(), MAX_TITLE_CHARS)
}

// ---------- Enums ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Low => "low",
            Severity::Medium => "medium",
            Severity::High => "high",
            Severity::Critical => "critical",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "low" => Ok(Severity::Low),
            "medium" => Ok(Severity::Medium),
            "high" => Ok(Severity::High),
            "critical" => Ok(Severity::Critical),
            _ => Err(validation(format!("unknown severity: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueStatus {
    Open,
    InProgress,
    Resolved,
    Closed,
}

impl IssueStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            IssueStatus::Open => "open",
            IssueStatus::InProgress => "in_progress",
            IssueStatus::Resolved => "resolved",
            IssueStatus::Closed => "closed",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "open" => Ok(IssueStatus::Open),
            "in_progress" => Ok(IssueStatus::InProgress),
            "resolved" => Ok(IssueStatus::Resolved),
            "closed" => Ok(IssueStatus::Closed),
            _ => Err(validation(format!("unknown issue status: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseStatus {
    Planned,
    Released,
    Archived,
}

impl ReleaseStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ReleaseStatus::Planned => "planned",
            ReleaseStatus::Released => "released",
            ReleaseStatus::Archived => "archived",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "planned" => Ok(ReleaseStatus::Planned),
            "released" => Ok(ReleaseStatus::Released),
            "archived" => Ok(ReleaseStatus::Archived),
            _ => Err(validation(format!("unknown release status: {s}"))),
        }
    }
}

/// How a commit link was matched (explicit user-chosen rule, §F4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchRule {
    Manual,
    TaskIdInSubject,
    TitleInSubject,
}

impl MatchRule {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchRule::Manual => "manual",
            MatchRule::TaskIdInSubject => "task_id_in_subject",
            MatchRule::TitleInSubject => "title_in_subject",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "manual" => Ok(MatchRule::Manual),
            "task_id_in_subject" => Ok(MatchRule::TaskIdInSubject),
            "title_in_subject" => Ok(MatchRule::TitleInSubject),
            _ => Err(validation(format!("unknown commit match rule: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitFileCategory {
    Staged,
    Unstaged,
    StagedAndUnstaged,
    Untracked,
    Conflicted,
}

impl GitFileCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            GitFileCategory::Staged => "staged",
            GitFileCategory::Unstaged => "unstaged",
            GitFileCategory::StagedAndUnstaged => "staged_and_unstaged",
            GitFileCategory::Untracked => "untracked",
            GitFileCategory::Conflicted => "conflicted",
        }
    }
}

// ---------- Record types ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildRepo {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub path: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl BuildRepo {
    pub fn new(project_id: &str, path: &str, name: &str) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            name: name.trim().to_string(),
            path: path.trim().to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("repository project_id", &self.project_id)?;
        check_title("repository name", &self.name)?;
        validate_repo_path(&self.path)?;
        Ok(())
    }
}

/// Validate an absolute repository path (the service canonicalizes it and
/// requires a `.git` entry before storing the canonical form).
pub fn validate_repo_path(path: &str) -> AppResult<()> {
    require_non_empty("repository path", path)?;
    let trimmed = path.trim();
    check_max_chars("repository path", trimmed, MAX_REPO_PATH_CHARS)?;
    if !trimmed.starts_with('/') {
        return Err(validation(
            "repository path must be absolute (start with '/')",
        ));
    }
    if trimmed.contains('\0') || trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(validation("repository path must not contain control characters"));
    }
    Ok(())
}

/// Display name for a repo path: the last path component, or the path itself.
pub fn repo_display_name(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches('/');
    match trimmed.rsplit('/').next() {
        Some(last) if !last.is_empty() => last.to_string(),
        _ => trimmed.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevCommand {
    pub id: String,
    pub project_id: String,
    pub repo_id: String,
    pub name: String,
    pub command: String,
    pub working_dir: String,
    pub timeout_seconds: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl DevCommand {
    pub fn new(
        project_id: &str,
        repo_id: &str,
        name: &str,
        command: &str,
        working_dir: &str,
        timeout_seconds: i64,
    ) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            repo_id: repo_id.to_string(),
            name: name.trim().to_string(),
            command: command.trim().to_string(),
            working_dir: validate_working_dir(working_dir)?,
            timeout_seconds,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("dev command project_id", &self.project_id)?;
        require_non_empty("dev command repo_id", &self.repo_id)?;
        check_title("dev command name", &self.name)?;
        // Parsing is the validation: refuses shell operators and bad quoting.
        parse_dev_command(&self.command)?;
        validate_working_dir(&self.working_dir)?;
        if !(MIN_TIMEOUT_SECONDS..=MAX_TIMEOUT_SECONDS).contains(&self.timeout_seconds) {
            return Err(validation(format!(
                "dev command timeout must be between {MIN_TIMEOUT_SECONDS} and {MAX_TIMEOUT_SECONDS} seconds"
            )));
        }
        Ok(())
    }
}

/// Normalize a dev-command working subdir: relative to the repo root, no
/// traversal. `""` and `"."` mean the repo root itself.
pub fn validate_working_dir(value: &str) -> AppResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Ok(String::new());
    }
    if trimmed.starts_with('/') {
        return Err(validation(
            "dev command working folder must be relative to the repository",
        ));
    }
    if trimmed.contains('\\') || trimmed.contains('\0') {
        return Err(validation(
            "dev command working folder must use '/' separators",
        ));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in trimmed.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                return Err(validation(
                    "dev command working folder must stay inside the repository",
                ))
            }
            other => parts.push(other),
        }
    }
    Ok(parts.join("/"))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevCommandRun {
    pub id: String,
    pub command_id: String,
    pub started_at: i64,
    pub finished_at: i64,
    pub exit_code: Option<i64>,
    pub timed_out: bool,
    pub truncated: bool,
    pub output: String,
    pub created_at: i64,
    pub revision: i64,
}

impl DevCommandRun {
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("dev command run command_id", &self.command_id)?;
        if self.finished_at < self.started_at {
            return Err(validation("dev command run finished before it started"));
        }
        check_max_chars("dev command run output", &self.output, MAX_STORED_OUTPUT_CHARS)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommitLink {
    pub id: String,
    pub repo_id: String,
    pub task_id: String,
    pub commit_hash: String,
    pub subject: String,
    pub matched_by: MatchRule,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl CommitLink {
    pub fn new(
        repo_id: &str,
        task_id: &str,
        commit_hash: &str,
        subject: &str,
        matched_by: MatchRule,
    ) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            repo_id: repo_id.to_string(),
            task_id: task_id.to_string(),
            commit_hash: validate_commit_hash(commit_hash)?,
            subject: subject.trim().to_string(),
            matched_by,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("commit link repo_id", &self.repo_id)?;
        require_non_empty("commit link task_id", &self.task_id)?;
        validate_commit_hash(&self.commit_hash)?;
        check_max_chars("commit link subject", &self.subject, MAX_TEXT_CHARS)?;
        Ok(())
    }
}

/// Normalize and validate a commit hash: 7–40 hex chars, lowercased.
pub fn validate_commit_hash(value: &str) -> AppResult<String> {
    let trimmed = value.trim().to_lowercase();
    let len = trimmed.chars().count();
    if !(7..=40).contains(&len)
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_hexdigit())
    {
        return Err(validation(
            "commit hash must be 7 to 40 hexadecimal characters",
        ));
    }
    Ok(trimmed)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildIssue {
    pub id: String,
    pub project_id: String,
    pub repo_id: Option<String>,
    pub task_id: Option<String>,
    pub title: String,
    pub body: String,
    pub severity: Severity,
    pub status: IssueStatus,
    pub environment: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl BuildIssue {
    pub fn new(
        project_id: &str,
        repo_id: Option<String>,
        task_id: Option<String>,
        title: &str,
        body: &str,
        severity: Severity,
        environment: &str,
    ) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            repo_id,
            task_id,
            title: title.trim().to_string(),
            body: body.trim().to_string(),
            severity,
            status: IssueStatus::Open,
            environment: environment.trim().to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("issue project_id", &self.project_id)?;
        check_title("issue title", &self.title)?;
        check_max_chars("issue details", &self.body, MAX_TEXT_CHARS)?;
        check_max_chars("issue environment", &self.environment, MAX_TEXT_CHARS)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseCheck {
    pub label: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildRelease {
    pub id: String,
    pub project_id: String,
    pub repo_id: Option<String>,
    pub version: String,
    pub status: ReleaseStatus,
    pub notes: String,
    pub known_issues: String,
    pub checks_json: String,
    pub released_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl BuildRelease {
    pub fn new(
        project_id: &str,
        repo_id: Option<String>,
        version: &str,
        notes: &str,
        known_issues: &str,
    ) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            repo_id,
            version: version.trim().to_string(),
            status: ReleaseStatus::Planned,
            notes: notes.trim().to_string(),
            known_issues: known_issues.trim().to_string(),
            checks_json: "[]".to_string(),
            released_at: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("release project_id", &self.project_id)?;
        require_non_empty("release version", &self.version)?;
        check_max_chars("release version", self.version.trim(), MAX_VERSION_CHARS)?;
        check_max_chars("release notes", &self.notes, MAX_TEXT_CHARS)?;
        check_max_chars("release known issues", &self.known_issues, MAX_TEXT_CHARS)?;
        parse_release_checks(&self.checks_json)?;
        Ok(())
    }
}

/// Parse and validate a release `checks_json` array (`[{label, done}]`).
pub fn parse_release_checks(json: &str) -> AppResult<Vec<ReleaseCheck>> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let checks: Vec<ReleaseCheck> = serde_json::from_str(trimmed)
        .map_err(|e| validation(format!("invalid release checks: {e}")))?;
    if checks.len() > MAX_RELEASE_CHECKS {
        return Err(validation(format!(
            "a release can have at most {MAX_RELEASE_CHECKS} checks"
        )));
    }
    for check in &checks {
        require_non_empty("release check label", &check.label)?;
        check_max_chars("release check label", check.label.trim(), MAX_CHECK_LABEL_CHARS)?;
    }
    Ok(checks)
}

/// Serialize checks back to compact JSON with trimmed labels.
pub fn serialize_release_checks(checks: &[ReleaseCheck]) -> AppResult<String> {
    if checks.len() > MAX_RELEASE_CHECKS {
        return Err(validation(format!(
            "a release can have at most {MAX_RELEASE_CHECKS} checks"
        )));
    }
    let mut normalized = Vec::with_capacity(checks.len());
    for check in checks {
        require_non_empty("release check label", &check.label)?;
        check_max_chars("release check label", check.label.trim(), MAX_CHECK_LABEL_CHARS)?;
        normalized.push(ReleaseCheck {
            label: check.label.trim().to_string(),
            done: check.done,
        });
    }
    Ok(serde_json::to_string(&normalized)?)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildSnippet {
    pub id: String,
    pub project_id: String,
    pub repo_id: Option<String>,
    pub title: String,
    pub language: String,
    pub code: String,
    pub source_ref: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl BuildSnippet {
    pub fn new(
        project_id: &str,
        repo_id: Option<String>,
        title: &str,
        language: &str,
        code: &str,
        source_ref: &str,
    ) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            repo_id,
            title: title.trim().to_string(),
            language: language.trim().to_string(),
            code: code.trim().to_string(),
            source_ref: source_ref.trim().to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("snippet project_id", &self.project_id)?;
        check_title("snippet title", &self.title)?;
        check_max_chars("snippet language", &self.language, MAX_TITLE_CHARS)?;
        require_non_empty("snippet code", &self.code)?;
        check_max_chars("snippet code", &self.code, MAX_CODE_CHARS)?;
        check_max_chars("snippet source reference", &self.source_ref, MAX_TEXT_CHARS)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvNote {
    pub id: String,
    pub project_id: String,
    pub repo_id: Option<String>,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl EnvNote {
    pub fn new(
        project_id: &str,
        repo_id: Option<String>,
        title: &str,
        body: &str,
    ) -> AppResult<Self> {
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            repo_id,
            title: title.trim().to_string(),
            body: body.trim().to_string(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("environment note project_id", &self.project_id)?;
        check_title("environment note title", &self.title)?;
        check_max_chars("environment note body", &self.body, MAX_TEXT_CHARS)?;
        Ok(())
    }
}

// ---------- Git parsing (pure) ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitFileStatus {
    pub path: String,
    pub orig_path: Option<String>,
    pub x: String,
    pub y: String,
    pub category: GitFileCategory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCommit {
    pub hash: String,
    pub short_hash: String,
    pub committed_at: i64,
    pub author: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitStatus {
    pub repo_id: String,
    pub branch: Option<String>,
    pub detached: bool,
    pub head_short: Option<String>,
    pub upstream: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub files: Vec<GitFileStatus>,
    pub commits: Vec<GitCommit>,
}

fn file_category(x: u8, y: u8) -> GitFileCategory {
    const CONFLICTS: [(u8, u8); 7] = [
        (b'D', b'D'),
        (b'A', b'U'),
        (b'U', b'D'),
        (b'U', b'A'),
        (b'D', b'U'),
        (b'A', b'A'),
        (b'U', b'U'),
    ];
    if CONFLICTS.contains(&(x, y)) {
        return GitFileCategory::Conflicted;
    }
    if x == b'?' && y == b'?' {
        return GitFileCategory::Untracked;
    }
    let staged = x != b' ' && x != b'?';
    let unstaged = y != b' ';
    match (staged, unstaged) {
        (true, true) => GitFileCategory::StagedAndUnstaged,
        (true, false) => GitFileCategory::Staged,
        _ => GitFileCategory::Unstaged,
    }
}

fn parse_branch_header(header: &str) -> (Option<String>, bool, Option<String>, i64, i64) {
    // Forms: "## main...origin/main [ahead 1, behind 2]", "## main...origin/main",
    // "## HEAD (no branch)", "## No commits yet on main".
    let rest = header.strip_prefix("## ").unwrap_or(header).trim();
    if rest == "HEAD (no branch)" || rest.starts_with("HEAD (") {
        return (None, true, None, 0, 0);
    }
    if let Some(branch) = rest.strip_prefix("No commits yet on ") {
        return (Some(branch.trim().to_string()), false, None, 0, 0);
    }
    let (names, counts) = match rest.split_once('[') {
        Some((n, c)) => (n.trim(), Some(c.trim_end_matches(']'))),
        None => (rest, None),
    };
    let (branch, upstream) = match names.split_once("...") {
        Some((b, u)) => (b.trim().to_string(), Some(u.trim().to_string())),
        None => (names.trim().to_string(), None),
    };
    let (mut ahead, mut behind) = (0i64, 0i64);
    if let Some(counts) = counts {
        for part in counts.split(',') {
            let part = part.trim();
            if let Some(v) = part.strip_prefix("ahead ") {
                ahead = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = part.strip_prefix("behind ") {
                behind = v.trim().parse().unwrap_or(0);
            }
        }
    }
    (Some(branch), false, upstream, ahead, behind)
}

/// Parse `git status --porcelain=v1 -z --branch` output. Commits stay empty;
/// the service fills them from [`parse_git_log`].
pub fn parse_git_status_porcelain_z(output: &str, repo_id: &str) -> AppResult<GitStatus> {
    let segments: Vec<&str> = output.split('\0').collect();
    let (mut branch, mut detached, mut upstream, mut ahead, mut behind) =
        (None, false, None, 0i64, 0i64);
    let mut files = Vec::new();
    let mut i = 0usize;
    while i < segments.len() {
        let seg = segments[i];
        i += 1;
        if seg.is_empty() {
            continue;
        }
        if let Some(header) = seg.strip_prefix("## ") {
            let parsed = parse_branch_header(header);
            branch = parsed.0;
            detached = parsed.1;
            upstream = parsed.2;
            ahead = parsed.3;
            behind = parsed.4;
            continue;
        }
        let bytes = seg.as_bytes();
        if bytes.len() < 4 || bytes[2] != b' ' {
            return Err(validation(format!(
                "unparsable git status entry: {seg:?}"
            )));
        }
        let (x, y) = (bytes[0], bytes[1]);
        let path = seg[3..].to_string();
        let mut orig_path = None;
        if x == b'R' || x == b'C' || y == b'R' || y == b'C' {
            // With -z the next NUL segment is the original path (order reversed).
            if i < segments.len() {
                let orig = segments[i].to_string();
                i += 1;
                if !orig.is_empty() {
                    orig_path = Some(orig);
                }
            }
        }
        files.push(GitFileStatus {
            path,
            orig_path,
            x: (x as char).to_string(),
            y: (y as char).to_string(),
            category: file_category(x, y),
        });
    }
    Ok(GitStatus {
        repo_id: repo_id.to_string(),
        branch,
        detached,
        head_short: None,
        upstream,
        ahead,
        behind,
        files,
        commits: Vec::new(),
    })
}

/// Parse `git log` output produced with
/// `--format=%H%x1f%h%x1f%ct%x1f%an%x1f%s%x1e` (records may additionally be
/// NUL- or newline-terminated depending on `-z`).
pub fn parse_git_log(output: &str) -> AppResult<Vec<GitCommit>> {
    let mut commits = Vec::new();
    for raw in output.split('\u{1e}') {
        let record = raw.trim_matches(|c| c == '\0' || c == '\n' || c == '\r');
        if record.is_empty() {
            continue;
        }
        let fields: Vec<&str> = record.split('\u{1f}').collect();
        if fields.len() != 5 {
            return Err(validation(format!(
                "unparsable git log record: {record:?}"
            )));
        }
        let committed_at: i64 = fields[2]
            .trim()
            .parse()
            .map_err(|_| validation(format!("unparsable git commit time: {:?}", fields[2])))?;
        commits.push(GitCommit {
            hash: fields[0].trim().to_string(),
            short_hash: fields[1].trim().to_string(),
            committed_at: committed_at * 1000,
            author: fields[3].to_string(),
            subject: fields[4].to_string(),
        });
    }
    Ok(commits)
}

// ---------- Commit-to-task matching (pure) ----------

/// Minimal task facts the matcher needs (the service maps domain tasks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionTask {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitSuggestion {
    pub commit_hash: String,
    pub task_id: String,
    pub matched_by: MatchRule,
}

/// Last 8 characters of an id (the `#xxxxxxxx` convention in commit
/// subjects). The tail is used deliberately: ids are UUIDv7, whose first
/// characters are a millisecond timestamp shared by every task created in
/// the same ~minute, while the trailing characters are random.
pub fn short_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    let start = chars.len().saturating_sub(8);
    chars[start..].iter().collect()
}

/// Suggest commit↔task pairs under one explicit rule. `Manual` suggests
/// nothing. Results are deduped and ordered by commit, then task order.
pub fn suggest_commit_tasks(
    commits: &[GitCommit],
    tasks: &[SuggestionTask],
    rule: MatchRule,
) -> Vec<CommitSuggestion> {
    if rule == MatchRule::Manual {
        return Vec::new();
    }
    let mut out: Vec<CommitSuggestion> = Vec::new();
    for commit in commits {
        let subject_lower = commit.subject.to_lowercase();
        for task in tasks {
            let matched = match rule {
                MatchRule::Manual => false,
                MatchRule::TaskIdInSubject => {
                    let id_lower = task.id.to_lowercase();
                    let tag = format!("#{}", short_id(&id_lower));
                    id_lower.len() > 8
                        && (subject_lower.contains(&id_lower) || subject_lower.contains(&tag))
                }
                MatchRule::TitleInSubject => {
                    let title = task.title.trim();
                    !title.is_empty() && subject_lower.contains(&title.to_lowercase())
                }
            };
            if matched
                && !out.iter().any(|s| {
                    s.commit_hash == commit.hash && s.task_id == task.id
                })
            {
                out.push(CommitSuggestion {
                    commit_hash: commit.hash.clone(),
                    task_id: task.id.clone(),
                    matched_by: rule,
                });
            }
        }
    }
    out
}

// ---------- VS Code argv (pure) ----------

/// Arguments (after the `code` program) to open a folder, or a file inside it.
/// With `line`, the CLI `--goto <file>:<line>` form is used; line is clamped
/// to ≥ 1. The caller validates that `file` stays inside the repo.
pub fn vscode_open_args(folder: &str, file: Option<&str>, line: Option<i64>) -> Vec<String> {
    match file {
        None => vec!["-r".to_string(), folder.to_string()],
        Some(f) => match line {
            Some(l) if l > 1 => vec![
                "-r".to_string(),
                "--goto".to_string(),
                format!("{f}:{}", l.max(1)),
            ],
            _ => vec!["-r".to_string(), f.to_string()],
        },
    }
}

// ---------- Dev-command tokenizing (pure) ----------

const SHELL_OPERATOR_TOKENS: [&str; 9] = [";", "&&", "||", "|", "&", ">", ">>", "<", "`",];

fn operator_error() -> AppError {
    validation(
        "dev commands run without a shell: shell operators (';', '&&', '|', '>', '<', backticks, '$(…)') are not allowed — quote them as literal arguments if they are data",
    )
}

/// Tokenize a stored dev-command string into argv. Shell-like quoting
/// (single/double quotes, backslash escapes) but **no shell**: unquoted
/// operators are refused, so the result is safe to execute directly.
/// Adjacent quoted/unquoted segments concatenate (like a shell word).
pub fn parse_dev_command(input: &str) -> AppResult<Vec<String>> {
    if input.trim().is_empty() {
        return Err(validation("dev command must not be empty"));
    }
    if input.chars().count() > MAX_COMMAND_CHARS {
        return Err(validation(format!(
            "dev command is too long (max {MAX_COMMAND_CHARS} characters)"
        )));
    }
    if input.contains('\n') || input.contains('\r') || input.contains('\0') {
        return Err(validation("dev command must be a single line"));
    }
    let chars: Vec<char> = input.chars().collect();
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
                i += 1;
            }
            '\'' => {
                in_token = true;
                i += 1;
                let mut closed = false;
                while i < chars.len() {
                    if chars[i] == '\'' {
                        closed = true;
                        i += 1;
                        break;
                    }
                    current.push(chars[i]);
                    i += 1;
                }
                if !closed {
                    return Err(validation("dev command has an unterminated single quote"));
                }
            }
            '"' => {
                in_token = true;
                i += 1;
                let mut closed = false;
                while i < chars.len() {
                    let d = chars[i];
                    if d == '"' {
                        closed = true;
                        i += 1;
                        break;
                    }
                    if d == '\\' && i + 1 < chars.len() && matches!(chars[i + 1], '"' | '\\') {
                        current.push(chars[i + 1]);
                        i += 2;
                        continue;
                    }
                    current.push(d);
                    i += 1;
                }
                if !closed {
                    return Err(validation("dev command has an unterminated double quote"));
                }
            }
            '\\' => {
                if i + 1 >= chars.len() {
                    return Err(validation("dev command ends with a dangling '\\'"));
                }
                in_token = true;
                current.push(chars[i + 1]);
                i += 2;
            }
            ';' | '|' | '&' | '<' | '>' | '`' => return Err(operator_error()),
            '$' => {
                if i + 1 < chars.len() && chars[i + 1] == '(' {
                    return Err(operator_error());
                }
                in_token = true;
                current.push(c);
                i += 1;
            }
            _ => {
                in_token = true;
                current.push(c);
                i += 1;
            }
        }
    }
    if in_token {
        tokens.push(current);
    }
    if tokens.is_empty() {
        return Err(validation("dev command must not be empty"));
    }
    if tokens.len() > MAX_COMMAND_TOKENS {
        return Err(validation(format!(
            "dev command has too many arguments (max {MAX_COMMAND_TOKENS})"
        )));
    }
    for token in &tokens {
        if token.chars().count() > MAX_TOKEN_CHARS {
            return Err(validation(format!(
                "dev command argument is too long (max {MAX_TOKEN_CHARS} characters)"
            )));
        }
        if SHELL_OPERATOR_TOKENS.contains(&token.as_str()) {
            return Err(operator_error());
        }
    }
    Ok(tokens)
}

// ---------- Repo file surface (next-gen BN-1) ----------

/// Directory names excluded from the repo file tree (build output and
/// dependency folders; `.git` and other dot-dirs are already skipped by the
/// filesystem scan).
pub const HEAVY_DIR_NAMES: [&str; 6] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    "__pycache__",
];

/// Maximum files returned by one repo listing.
pub const MAX_REPO_FILE_ENTRIES: usize = 5000;

/// True when any path segment is a heavy directory name.
pub fn repo_path_is_heavy(path: &str) -> bool {
    path.split('/')
        .any(|seg| HEAVY_DIR_NAMES.contains(&seg))
}

/// Workspace tab id encoding for a repo file:
/// `"<repo_id>::<relative_path>"` (repo ids are UUIDs without `::`, so
/// splitting on the first `::` is unambiguous even for paths containing it).
pub fn encode_build_file_tab_id(repo_id: &str, relative_path: &str) -> String {
    format!("{repo_id}::{relative_path}")
}

pub fn parse_build_file_tab_id(tab_id: &str) -> Option<(String, String)> {
    let (repo_id, path) = tab_id.split_once("::")?;
    if repo_id.is_empty() || path.is_empty() {
        return None;
    }
    Some((repo_id.to_string(), path.to_string()))
}

// ---------- Unified diff parsing (BN-5, pure) ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineKind {
    Context,
    Add,
    Del,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunk {
    pub old_start: i64,
    pub old_len: i64,
    pub new_start: i64,
    pub new_len: i64,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedDiffFile {
    pub old_path: String,
    pub new_path: String,
    /// "added" | "deleted" | "modified"
    pub change_kind: String,
    pub binary: bool,
    pub hunks: Vec<DiffHunk>,
}

fn strip_diff_prefix(path: &str) -> String {
    // git emits a/<path> and b/<path>; /dev/null stays as-is.
    if path == "/dev/null" {
        return path.to_string();
    }
    for prefix in ["a/", "b/"] {
        if let Some(rest) = path.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    path.to_string()
}

fn parse_hunk_header(line: &str) -> Option<(i64, i64, i64, i64)> {
    // @@ -old[,len] +new[,len] @@ optional context
    let inner = line.strip_prefix("@@ ")?.trim_end_matches(" @@");
    let inner = inner.strip_suffix(" @@").unwrap_or(inner);
    let mut parts = inner.split_whitespace();
    let old = parts.next()?;
    let new = parts.next()?;
    let parse_range = |token: &str, sign: char| -> Option<(i64, i64)> {
        let rest = token.strip_prefix(sign)?;
        match rest.split_once(',') {
            Some((start, len)) => Some((start.parse().ok()?, len.parse().ok()?)),
            None => Some((rest.parse().ok()?, 1)),
        }
    };
    let (old_start, old_len) = parse_range(old, '-')?;
    let (new_start, new_len) = parse_range(new, '+')?;
    Some((old_start, old_len, new_start, new_len))
}

/// Parse unified diff output from `git diff` (no color). Tolerates leading
/// garbage before the first `diff --git` header by skipping it.
pub fn parse_unified_diff(output: &str) -> Vec<ParsedDiffFile> {
    let mut files: Vec<ParsedDiffFile> = Vec::new();
    let mut current: Option<ParsedDiffFile> = None;
    let mut in_hunk = false;

    let finish = |files: &mut Vec<ParsedDiffFile>, current: &mut Option<ParsedDiffFile>| {
        if let Some(f) = current.take() {
            files.push(f);
        }
    };

    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            finish(&mut files, &mut current);
            // `a/<old> b/<new>` — paths with spaces are ambiguous in this
            // header; the ---/+++ lines below are authoritative.
            let mut split = rest.rsplitn(2, ' ');
            let new_path = strip_diff_prefix(split.next().unwrap_or(""));
            let old_path = strip_diff_prefix(split.next().unwrap_or(""));
            current = Some(ParsedDiffFile {
                old_path,
                new_path,
                change_kind: "modified".to_string(),
                binary: false,
                hunks: Vec::new(),
            });
            in_hunk = false;
            continue;
        }
        let Some(file) = current.as_mut() else {
            continue;
        };
        if let Some(h) = line.strip_prefix("--- ") {
            file.old_path = strip_diff_prefix(h.trim());
            continue;
        }
        if let Some(h) = line.strip_prefix("+++ ") {
            file.new_path = strip_diff_prefix(h.trim());
            continue;
        }
        if line.starts_with("Binary files ") && line.ends_with(" differ") {
            file.binary = true;
            continue;
        }
        if let Some((old_start, old_len, new_start, new_len)) = parse_hunk_header(line) {
            file.hunks.push(DiffHunk {
                old_start,
                old_len,
                new_start,
                new_len,
                lines: Vec::new(),
            });
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            continue;
        }
        if line.starts_with('\\') {
            continue; // "\ No newline at end of file" marker
        }
        let Some(hunk) = file.hunks.last_mut() else {
            continue;
        };
        if let Some(rest) = line.strip_prefix('+') {
            hunk.lines.push(DiffLine { kind: DiffLineKind::Add, text: rest.to_string() });
        } else if let Some(rest) = line.strip_prefix('-') {
            hunk.lines.push(DiffLine { kind: DiffLineKind::Del, text: rest.to_string() });
        } else if let Some(rest) = line.strip_prefix(' ') {
            hunk.lines.push(DiffLine { kind: DiffLineKind::Context, text: rest.to_string() });
        } else if line.is_empty() {
            // git emits a truly empty context line as a single space; keep
            // tolerance for trimmed output.
            hunk.lines.push(DiffLine { kind: DiffLineKind::Context, text: String::new() });
        }
    }
    finish(&mut files, &mut current);

    for file in &mut files {
        file.change_kind = if file.old_path == "/dev/null" {
            "added".to_string()
        } else if file.new_path == "/dev/null" {
            "deleted".to_string()
        } else {
            "modified".to_string()
        };
    }
    files
}

// ---------- Git blame + repo text search (BN-7, pure) ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlameLine {
    pub line: i64,
    pub author: String,
    pub author_time: i64,
    pub commit_hash: String,
    pub summary: String,
    pub content: String,
}

fn parse_blame_header(raw: &str) -> Option<(String, i64)> {
    let mut parts = raw.split_whitespace();
    let raw_hash = parts.next()?;
    let hash = raw_hash.trim_start_matches('^');
    if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let _orig_line: i64 = parts.next()?.parse().ok()?;
    let final_line: i64 = parts.next()?.parse().ok()?;
    Some((hash.to_string(), final_line))
}

/// Parse `git blame --porcelain` (or `--line-porcelain`) output. Each block
/// starts with `<40-hex> <orig> <final> [count]`, followed by optional
/// `key value` metadata headers (`author`, `author-time`, `summary`, …), and
/// ends with a tab-prefixed source line. Under `--porcelain`, git omits
/// metadata headers when a commit hash reappears later in the file, so we
/// cache commit metadata by hash and carry it forward.
pub fn parse_git_blame(output: &str) -> Vec<BlameLine> {
    let mut lines: Vec<BlameLine> = Vec::new();
    let mut meta: std::collections::HashMap<String, (String, i64, String)> =
        std::collections::HashMap::new();
    let mut current: Option<BlameLine> = None;

    let flush = |lines: &mut Vec<BlameLine>,
                 meta: &mut std::collections::HashMap<String, (String, i64, String)>,
                 current: &mut Option<BlameLine>| {
        if let Some(mut done) = current.take() {
            if let Some((a, t, s)) = meta.get(&done.commit_hash) {
                if done.author.is_empty() {
                    done.author = a.clone();
                }
                if done.author_time == 0 {
                    done.author_time = *t;
                }
                if done.summary.is_empty() {
                    done.summary = s.clone();
                }
            }
            if !done.author.is_empty() || done.author_time != 0 || !done.summary.is_empty() {
                meta.insert(
                    done.commit_hash.clone(),
                    (done.author.clone(), done.author_time, done.summary.clone()),
                );
            }
            lines.push(done);
        }
    };

    for raw in output.lines() {
        if let Some(entry) = current.as_mut() {
            if let Some(content) = raw.strip_prefix('\t') {
                entry.content = content.to_string();
                flush(&mut lines, &mut meta, &mut current);
                continue;
            }
        }
        if let Some((hash, final_line)) = parse_blame_header(raw) {
            flush(&mut lines, &mut meta, &mut current);
            current = Some(BlameLine {
                line: final_line,
                author: String::new(),
                author_time: 0,
                commit_hash: hash,
                summary: String::new(),
                content: String::new(),
            });
            continue;
        }
        let Some(entry) = current.as_mut() else {
            continue;
        };
        if let Some(v) = raw.strip_prefix("author ") {
            if entry.author.is_empty() {
                entry.author = v.to_string();
            }
        } else if let Some(v) = raw.strip_prefix("author-time ") {
            if entry.author_time == 0 {
                entry.author_time = v.trim().parse::<i64>().unwrap_or(0) * 1000;
            }
        } else if let Some(v) = raw.strip_prefix("summary ") {
            if entry.summary.is_empty() {
                entry.summary = v.to_string();
            }
        }
    }
    flush(&mut lines, &mut meta, &mut current);
    lines.sort_by_key(|l| l.line);
    lines
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Find the 1-based character column of the first match of `query` in `line`,
/// supporting whole-word identifier boundaries and case sensitivity safely
/// across multi-byte UTF-8 text.
pub fn find_text_match_column(
    line: &str,
    query: &str,
    whole_word: bool,
    case_sensitive: bool,
) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    let haystack_owned;
    let needle_owned;
    let (haystack, needle) = if case_sensitive {
        (line, query)
    } else {
        haystack_owned = line.to_lowercase();
        needle_owned = query.to_lowercase();
        (haystack_owned.as_str(), needle_owned.as_str())
    };
    if needle.is_empty() {
        return None;
    }
    let mut from = 0;
    while from <= haystack.len() {
        let Some(rel) = haystack[from..].find(needle) else {
            return None;
        };
        let idx = from + rel;
        let after_idx = idx + needle.len();
        let word_ok = if whole_word {
            let before_ok = idx == 0 || !haystack[..idx].chars().last().is_some_and(is_ident_char);
            let after_ok = after_idx >= haystack.len()
                || !haystack[after_idx..].chars().next().is_some_and(is_ident_char);
            before_ok && after_ok
        } else {
            true
        };
        if word_ok {
            return Some(haystack[..idx].chars().count() + 1);
        }
        let step = haystack[idx..].chars().next().map_or(1, char::len_utf8);
        from = idx + step;
    }
    None
}

/// True when `word` occurs in `line` as a whole word (identifier boundaries).
pub fn line_contains_whole_word(line: &str, word: &str) -> bool {
    find_text_match_column(line, word, true, true).is_some()
}

/// Truncate a string to at most `max_chars` Unicode scalar values, appending
/// an ellipsis when trimmed.
pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut iter = s.chars();
    let head: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

// ---------- AI chat pure rules (BN-9, Stage E controls) ----------

pub const AI_KEYCHAIN_SERVICE: &str = "NgWorkbench";
pub const AI_KEYCHAIN_ACCOUNT: &str = "build-ai-api-key";
pub const MAX_AI_BASE_URL_CHARS: usize = 512;
pub const MAX_AI_MODEL_CHARS: usize = 128;
pub const MAX_AI_PROMPT_CHARS: usize = 32_000;
pub const MAX_AI_ATTACHMENTS: usize = 10;
pub const MAX_AI_ATTACHMENT_LABEL_CHARS: usize = 200;
pub const MAX_AI_TOTAL_ATTACHMENT_CHARS: usize = 120_000;
pub const MAX_AI_API_KEY_CHARS: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiAttachmentInput {
    pub label: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiChatSession {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiChatMessage {
    pub id: String,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub attachments_json: String,
    pub created_at: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiAuditEntry {
    pub id: String,
    pub project_id: String,
    pub session_id: Option<String>,
    pub provider_host: String,
    pub model: String,
    pub attachment_summary: String,
    pub prompt_chars: i64,
    pub response_chars: i64,
    pub created_at: i64,
}

/// Validate a user-configured OpenAI-compatible base URL.
/// Returns `(normalized_url_without_trailing_slash, host_display, is_loopback)`.
/// Refuses non-http(s) schemes, control chars/whitespace, and embedded credentials.
pub fn validate_ai_base_url(raw: &str) -> AppResult<(String, String, bool)> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "AI base URL cannot be empty",
        ));
    }
    if trimmed.chars().count() > MAX_AI_BASE_URL_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("AI base URL exceeds {MAX_AI_BASE_URL_CHARS} characters"),
        ));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "AI base URL must not contain spaces or control characters",
        ));
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| {
            AppError::new(
                ErrorKind::Validation,
                "AI base URL must start with https:// or http://",
            )
        })?;
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(AppError::new(
            ErrorKind::Validation,
            "AI base URL must include a host without embedded credentials",
        ));
    }
    let host = if authority.starts_with('[') {
        let end = authority.find(']').ok_or_else(|| {
            AppError::new(ErrorKind::Validation, "AI base URL has malformed IPv6 host")
        })?;
        &authority[..=end]
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "AI base URL is missing a host",
        ));
    }
    let lower_host = host.to_ascii_lowercase();
    let is_loopback = lower_host == "localhost"
        || lower_host == "127.0.0.1"
        || lower_host == "[::1]"
        || lower_host.ends_with(".localhost");
    Ok((trimmed.to_string(), lower_host, is_loopback))
}

pub fn validate_ai_model(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "AI model name cannot be empty",
        ));
    }
    if trimmed.chars().count() > MAX_AI_MODEL_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("AI model name exceeds {MAX_AI_MODEL_CHARS} characters"),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "AI model name contains control characters",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_ai_api_key(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "API key cannot be empty",
        ));
    }
    if trimmed.chars().count() > MAX_AI_API_KEY_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("API key exceeds {MAX_AI_API_KEY_CHARS} characters"),
        ));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "API key must not contain whitespace or newlines",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_ai_send_input(
    prompt: &str,
    attachments: &[AiAttachmentInput],
) -> AppResult<(String, Vec<AiAttachmentInput>)> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "message prompt cannot be empty",
        ));
    }
    if trimmed.chars().count() > MAX_AI_PROMPT_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("message prompt exceeds {MAX_AI_PROMPT_CHARS} characters"),
        ));
    }
    if attachments.len() > MAX_AI_ATTACHMENTS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("at most {MAX_AI_ATTACHMENTS} context attachments can be sent at once"),
        ));
    }
    let mut total_chars = 0usize;
    let mut clean: Vec<AiAttachmentInput> = Vec::with_capacity(attachments.len());
    for att in attachments {
        let label = att.label.trim();
        if label.is_empty() || label.chars().count() > MAX_AI_ATTACHMENT_LABEL_CHARS {
            return Err(AppError::new(
                ErrorKind::Validation,
                "each attachment must have a non-empty label",
            ));
        }
        total_chars += att.content.chars().count();
        if total_chars > MAX_AI_TOTAL_ATTACHMENT_CHARS {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!(
                    "attached context exceeds {MAX_AI_TOTAL_ATTACHMENT_CHARS} characters total"
                ),
            ));
        }
        clean.push(AiAttachmentInput {
            label: label.to_string(),
            content: att.content.clone(),
        });
    }
    Ok((trimmed.to_string(), clean))
}

/// Build the exact user message body sent to the AI provider: ONLY the
/// explicitly attached context blocks plus the user's prompt.
pub fn build_ai_user_wire_content(prompt: &str, attachments: &[AiAttachmentInput]) -> String {
    if attachments.is_empty() {
        return prompt.to_string();
    }
    let mut out = String::new();
    for att in attachments {
        out.push_str("--- Attached context: ");
        out.push_str(&att.label);
        out.push_str(" ---\n");
        out.push_str(&att.content);
        if !att.content.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str(prompt);
    out
}

/// Metadata-only summary stored in `ai_audit.attachment_summary` (never file
/// contents or secrets).
pub fn format_attachment_summary(attachments: &[AiAttachmentInput]) -> String {
    if attachments.is_empty() {
        return "none".to_string();
    }
    attachments
        .iter()
        .map(|a| format!("{} ({} chars)", a.label, a.content.chars().count()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Extract `choices[0].message.content` from an OpenAI-compatible JSON reply.
pub fn parse_openai_chat_reply(body: &str) -> AppResult<String> {
    let parsed: serde_json::Value = serde_json::from_str(body).map_err(|e| {
        AppError::new(
            ErrorKind::IntegrationUnavailable,
            format!("AI provider returned invalid JSON: {e}"),
        )
    })?;
    if let Some(err_msg) = parsed
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(AppError::new(
            ErrorKind::IntegrationUnavailable,
            format!("AI provider error: {}", truncate_chars(err_msg, 300)),
        ));
    }
    let content = parsed
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|first| first.get("message"))
        .and_then(|msg| msg.get("content"))
        .and_then(|c| c.as_str())
        .ok_or_else(|| {
            AppError::new(
                ErrorKind::IntegrationUnavailable,
                "AI provider response did not include choices[0].message.content",
            )
        })?;
    Ok(content.to_string())
}

// ---------- BI-1: Repo file CRUD validation & search/replace helpers ----------

/// Maximum length of a repo-relative path for create/rename/trash.
pub const MAX_REPO_REL_PATH_CHARS: usize = 512;

/// Validate a repo-relative file or folder path for create/rename/trash.
/// Rejects absolute paths, backslashes, traversal (`..`/`.`), empty segments,
/// control characters, and `.git` (case-insensitive) at any segment.
pub fn validate_repo_relative_path(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path cannot be empty",
        ));
    }
    if trimmed.chars().count() > MAX_REPO_REL_PATH_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("path exceeds {MAX_REPO_REL_PATH_CHARS} characters"),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path cannot contain control characters",
        ));
    }
    if trimmed.starts_with('/') || trimmed.ends_with('/') || trimmed.contains('\\') {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path must be relative, use '/', and not start or end with '/'",
        ));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(AppError::new(
                ErrorKind::Validation,
                "path contains an invalid segment (empty, '.', or '..')",
            ));
        }
        if seg.eq_ignore_ascii_case(".git") {
            return Err(AppError::new(
                ErrorKind::Validation,
                "'.git' cannot be created, renamed, or deleted from the file tree",
            ));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

fn wildcard_match_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti: usize = 0;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Match a repo-relative path against an optional comma-separated filter
/// (supports `*`/`?` wildcards or plain path substrings, case-insensitive).
pub fn path_matches_filter(path: &str, filter: Option<&str>) -> bool {
    let Some(raw) = filter else {
        return true;
    };
    let patterns: Vec<&str> = raw
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if patterns.is_empty() {
        return true;
    }
    let file_name = path.rsplit('/').next().unwrap_or(path);
    let path_lower = path.to_lowercase();
    for pat in patterns {
        if pat.contains('*') || pat.contains('?') {
            let target = if pat.contains('/') { path } else { file_name };
            if wildcard_match_ci(pat, target) {
                return true;
            }
        } else if path_lower.contains(&pat.to_lowercase()) {
            return true;
        }
    }
    false
}

/// Replace all literal matches of `query` in `content` (preserving exact line
/// endings), returning `(new_content, match_count, changed_line_previews)`.
/// `changed_line_previews` contains up to `max_previews` `(line_1based, before, after)`.
pub fn replace_text_in_content(
    content: &str,
    query: &str,
    replacement: &str,
    whole_word: bool,
    case_sensitive: bool,
    max_previews: usize,
) -> (String, usize, Vec<(i64, String, String)>) {
    if query.is_empty() {
        return (content.to_string(), 0, Vec::new());
    }
    let query_chars: Vec<char> = if case_sensitive {
        query.chars().collect()
    } else {
        query.to_lowercase().chars().collect()
    };
    let q_len = query_chars.len();
    if q_len == 0 {
        return (content.to_string(), 0, Vec::new());
    }

    let mut out = String::with_capacity(content.len());
    let mut total_matches: usize = 0;
    let mut previews: Vec<(i64, String, String)> = Vec::new();

    for (idx, chunk) in content.split_inclusive('\n').enumerate() {
        let (line_body, ending) = if let Some(stripped) = chunk.strip_suffix("\r\n") {
            (stripped, "\r\n")
        } else if let Some(stripped) = chunk.strip_suffix('\n') {
            (stripped, "\n")
        } else {
            (chunk, "")
        };

        let orig_chars: Vec<char> = line_body.chars().collect();
        let cmp_chars: Vec<char> = if case_sensitive {
            orig_chars.clone()
        } else {
            // Map per-char lowercasing safely; for multi-char case folds fall back to single-line search.
            let lowered: Vec<char> = line_body.to_lowercase().chars().collect();
            if lowered.len() == orig_chars.len() {
                lowered
            } else {
                orig_chars
                    .iter()
                    .map(|c| c.to_lowercase().next().unwrap_or(*c))
                    .collect()
            }
        };

        let mut new_line = String::with_capacity(line_body.len());
        let mut line_matches: usize = 0;
        let mut i = 0usize;
        while i < orig_chars.len() {
            let matched = if i + q_len <= cmp_chars.len() && cmp_chars[i..i + q_len] == query_chars[..] {
                if whole_word {
                    let before_ok = i == 0 || !is_ident_char(orig_chars[i - 1]);
                    let after_ok = i + q_len == orig_chars.len() || !is_ident_char(orig_chars[i + q_len]);
                    before_ok && after_ok
                } else {
                    true
                }
            } else {
                false
            };

            if matched {
                new_line.push_str(replacement);
                line_matches += 1;
                i += q_len;
            } else {
                new_line.push(orig_chars[i]);
                i += 1;
            }
        }

        if line_matches > 0 {
            total_matches += line_matches;
            if previews.len() < max_previews {
                previews.push((
                    (idx + 1) as i64,
                    truncate_chars(line_body.trim(), 200),
                    truncate_chars(new_line.trim(), 200),
                ));
            }
        }
        out.push_str(&new_line);
        out.push_str(ending);
    }

    (out, total_matches, previews)
}
