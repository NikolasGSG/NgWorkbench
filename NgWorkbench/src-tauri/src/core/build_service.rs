//! Build studio service (Stage D): repository links, read-only Git status,
//! VS Code detection/launch (coordinated window, O-07), and — in later
//! slices — dev-command execution and the tracker records. Commands call
//! these functions; they call repositories and the pure `build` module.
//! The only subprocesses ever run are fixed-argv `git` reads, the `code`
//! CLI handoff, and user-stored dev commands tokenized to argv (no shell).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rusqlite::Connection;
use serde::Serialize;

use crate::core::build::{
    parse_git_log, parse_git_status_porcelain_z, repo_display_name, validate_repo_path,
    vscode_open_args, BuildRepo, GitStatus,
};
use crate::core::domain::Project;
use crate::core::{files, repositories};
use crate::error::{AppError, AppResult, ErrorKind};

/// Git subprocess timeout.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum bytes captured from one git invocation.
pub const GIT_MAX_OUTPUT_BYTES: usize = 1024 * 1024;

fn require_project(conn: &Connection, id: &str) -> AppResult<Project> {
    repositories::get_project(conn, id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))
}

fn require_live_repo(conn: &Connection, id: &str) -> AppResult<BuildRepo> {
    repositories::get_build_repo(conn, id)?
        .filter(|r| r.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "repository not found"))
}

/// The optional task must exist, must not be deleted, and must belong to the
/// same project (mirrors the Plan reporting scope rule).
fn require_project_task(
    conn: &Connection,
    project_id: &str,
    task_id: Option<&str>,
) -> AppResult<Option<String>> {
    let Some(tid) = task_id else {
        return Ok(None);
    };
    let task = repositories::get_task(conn, tid)?
        .filter(|t| t.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    if task.project_id != project_id {
        return Err(AppError::new(
            ErrorKind::Validation,
            "task does not belong to this project",
        ));
    }
    Ok(Some(task.title))
}

// ---------- Capped subprocess runner (shared by git reads and dev runs) ----------

#[derive(Debug, Clone, PartialEq)]
pub struct CapturedOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub truncated: bool,
}

fn spawn_reader<R: Read + Send + 'static>(mut reader: R, max_bytes: usize) -> std::thread::JoinHandle<(Vec<u8>, bool)> {
    std::thread::spawn(move || {
        let mut stored: Vec<u8> = Vec::new();
        let mut overflow = false;
        let mut chunk = [0u8; 8192];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let data = &chunk[..n];
                    if stored.len() < max_bytes {
                        let take = (max_bytes - stored.len()).min(data.len());
                        stored.extend_from_slice(&data[..take]);
                        if take < data.len() {
                            overflow = true;
                        }
                    } else {
                        overflow = true;
                    }
                }
                Err(_) => break,
            }
        }
        (stored, overflow)
    })
}

/// Run a program with fixed argv (never through a shell), capturing stdout
/// and stderr up to `max_bytes` each, killing it after `timeout`.
/// A missing program is `IntegrationUnavailable`, not a crash.
pub fn run_capped(
    program: &str,
    args: &[String],
    cwd: &Path,
    timeout: Duration,
    max_bytes: usize,
) -> AppResult<CapturedOutput> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if program == "git" {
        cmd.env("GIT_TERMINAL_PROMPT", "0");
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::new(
                    ErrorKind::IntegrationUnavailable,
                    format!("'{program}' was not found on PATH"),
                )
            } else {
                AppError::new(ErrorKind::Io, format!("could not start '{program}': {e}"))
            }
        })?;
    let stdout_handle = spawn_reader(child.stdout.take().expect("stdout piped"), max_bytes);
    let stderr_handle = spawn_reader(child.stderr.take().expect("stderr piped"), max_bytes);
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait().ok();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                return Err(AppError::new(
                    ErrorKind::Io,
                    format!("waiting for '{program}': {e}"),
                ))
            }
        }
    };
    let (stdout_bytes, out_overflow) = stdout_handle.join().unwrap_or_default();
    let (stderr_bytes, err_overflow) = stderr_handle.join().unwrap_or_default();
    Ok(CapturedOutput {
        stdout: String::from_utf8_lossy(&stdout_bytes).to_string(),
        stderr: String::from_utf8_lossy(&stderr_bytes).to_string(),
        exit_code: status.and_then(|s| s.code()),
        timed_out,
        truncated: out_overflow || err_overflow,
    })
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().to_string()
}

// ---------- Repository links ----------

/// Canonicalize a user-supplied repo path and verify it is a Git working
/// tree (a `.git` directory, or a `.git` file for worktrees/submodules).
fn canonical_repo_path(path_input: &str) -> AppResult<PathBuf> {
    validate_repo_path(path_input)?;
    let canonical = Path::new(path_input.trim()).canonicalize().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::new(ErrorKind::NotFound, "repository folder does not exist")
        } else {
            AppError::new(ErrorKind::Io, format!("could not resolve repository folder: {e}"))
        }
    })?;
    if !canonical.is_dir() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "repository path is not a folder",
        ));
    }
    let marker = canonical.join(".git");
    if !marker.exists() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "not a Git repository (no .git found in that folder)",
        ));
    }
    Ok(canonical)
}

/// Link a local Git repo to a project. The folder is never moved or modified.
/// A blank name derives from the folder name; linking the same canonical
/// path twice to one project is a Conflict.
pub fn create_build_repo(
    conn: &Connection,
    project_id: &str,
    path_input: &str,
    name_input: &str,
) -> AppResult<BuildRepo> {
    require_project(conn, project_id)?;
    let canonical = canonical_repo_path(path_input)?;
    let path_string = canonical.to_string_lossy().to_string();
    if repositories::find_live_build_repo_by_path(conn, project_id, &path_string)?.is_some() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "this repository is already linked to the project",
        ));
    }
    let name = {
        let trimmed = name_input.trim();
        if trimmed.is_empty() {
            repo_display_name(&path_string)
        } else {
            trimmed.to_string()
        }
    };
    let repo = BuildRepo::new(project_id, &path_string, &name)?;
    repo.validate()?;
    repositories::create_build_repo(conn, &repo)?;
    Ok(repo)
}

pub fn list_build_repos(conn: &Connection, project_id: &str) -> AppResult<Vec<BuildRepo>> {
    require_project(conn, project_id)?;
    repositories::list_build_repos(conn, project_id)
}

pub fn get_build_repo(conn: &Connection, repo_id: &str) -> AppResult<BuildRepo> {
    require_live_repo(conn, repo_id)
}

/// Remove the link only. The repository folder and its files are untouched.
pub fn delete_build_repo(conn: &Connection, repo_id: &str) -> AppResult<()> {
    require_live_repo(conn, repo_id)?;
    repositories::soft_delete_build_repo(conn, repo_id)
}

/// Re-resolve a stored repo path (it may have moved since linking).
fn live_repo_dir(repo: &BuildRepo) -> AppResult<PathBuf> {
    let canonical = Path::new(&repo.path).canonicalize().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::new(
                ErrorKind::NotFound,
                "repository folder no longer exists at the linked path",
            )
        } else {
            AppError::new(ErrorKind::Io, format!("could not resolve repository folder: {e}"))
        }
    })?;
    if !canonical.is_dir() || !canonical.join(".git").exists() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "linked folder is no longer a Git repository",
        ));
    }
    Ok(canonical)
}

// ---------- Git status (read-only) ----------

fn run_git(args: &[&str], cwd: &Path) -> AppResult<CapturedOutput> {
    let string_args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let captured = run_capped("git", &string_args, cwd, GIT_TIMEOUT, GIT_MAX_OUTPUT_BYTES)?;
    if captured.timed_out {
        return Err(AppError::new(
            ErrorKind::Io,
            "git timed out reading the repository",
        ));
    }
    if captured.exit_code != Some(0) {
        let detail = first_line(&captured.stderr);
        let message = if detail.is_empty() {
            "git could not read this repository".to_string()
        } else {
            format!("git could not read this repository: {detail}")
        };
        return Err(AppError::new(ErrorKind::Io, message));
    }
    Ok(captured)
}

/// Branch, changed files, and recent commits for a linked repo.
/// Read-only: fixed argv, no network, no repository writes.
pub fn get_git_status(conn: &Connection, repo_id: &str) -> AppResult<GitStatus> {
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let status_out = run_git(
        &["status", "--porcelain=v1", "-z", "--branch", "--untracked-files=normal"],
        &dir,
    )?;
    let mut status = parse_git_status_porcelain_z(&status_out.stdout, &repo.id)?;
    let log_out = run_git(
        &[
            "log",
            "-n",
            "20",
            "--format=%H%x1f%h%x1f%ct%x1f%an%x1f%s%x1e",
        ],
        &dir,
    )?;
    status.commits = parse_git_log(&log_out.stdout)?;
    status.head_short = status
        .commits
        .first()
        .map(|c| c.short_hash.clone());
    if status.head_short.is_none() {
        // Empty repository (no commits yet): best-effort short HEAD.
        if let Ok(rev) = run_git(&["rev-parse", "--short", "HEAD"], &dir) {
            let short = rev.stdout.trim().to_string();
            if !short.is_empty() {
                status.head_short = Some(short);
            }
        }
    }
    Ok(status)
}

// ---------- VS Code (coordinated window, O-07) ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VsCodeStatus {
    pub installed: bool,
    pub code_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VsCodeOpenResult {
    pub repo_id: String,
    pub target: String,
    pub project_name: String,
    pub task_title: Option<String>,
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match path.metadata() {
            Ok(meta) => meta.permissions().mode() & 0o111 != 0,
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Find the VS Code CLI: first executable `code` on PATH, then the standard
/// macOS app-bundle shim (which covers PATH-less launches).
pub fn find_code() -> Option<PathBuf> {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("code");
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    let bundle = Path::new(
        "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
    );
    if is_executable_file(bundle) {
        return Some(bundle.to_path_buf());
    }
    None
}

pub fn get_vscode_status() -> VsCodeStatus {
    match find_code() {
        Some(path) => VsCodeStatus {
            installed: true,
            code_path: Some(path.to_string_lossy().to_string()),
        },
        None => VsCodeStatus {
            installed: false,
            code_path: None,
        },
    }
}

/// Detached spawn used in production; tests inject a recorder instead.
fn spawn_detached(program: &Path, args: &[String]) -> AppResult<()> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            AppError::new(
                ErrorKind::IntegrationUnavailable,
                format!("could not start VS Code ('{}'): {e}", program.display()),
            )
        })?;
    Ok(())
}

/// Injectable spawner for VS Code launches (tests pass a recorder so nothing
/// is ever launched headlessly); production uses [`spawn_detached`].
pub type SpawnFn<'a> = &'a dyn Fn(&Path, &[String]) -> AppResult<()>;

pub fn open_in_vscode_with(
    conn: &Connection,
    repo_id: &str,
    relative_path: Option<&str>,
    line: Option<i64>,
    task_id: Option<&str>,
    code_path: Option<PathBuf>,
    spawn: SpawnFn<'_>,
) -> AppResult<VsCodeOpenResult> {
    let repo = require_live_repo(conn, repo_id)?;
    let project = require_project(conn, &repo.project_id)?;
    let task_title = require_project_task(conn, &repo.project_id, task_id)?;
    let dir = live_repo_dir(&repo)?;
    let folder = dir.to_string_lossy().to_string();

    let (target, file_arg): (String, Option<String>) = match relative_path {
        Some(rel) if !rel.trim().is_empty() => {
            let resolved = files::resolve_under_root(&dir, rel.trim())?;
            if !resolved.exists() {
                return Err(AppError::new(
                    ErrorKind::NotFound,
                    format!("file is missing in the repository: {rel}"),
                ));
            }
            let display = resolved.to_string_lossy().to_string();
            if resolved.is_dir() {
                (display, None)
            } else {
                (display.clone(), Some(display))
            }
        }
        _ => (folder.clone(), None),
    };
    let target_folder = match &file_arg {
        None => target.clone(),
        Some(_) => folder.clone(),
    };

    let code = code_path.ok_or_else(|| {
        AppError::new(
            ErrorKind::IntegrationUnavailable,
            "VS Code CLI ('code') was not found — install VS Code or add its CLI to PATH; the repository files remain available in Finder",
        )
    })?;
    let args = vscode_open_args(&target_folder, file_arg.as_deref(), line);
    spawn(&code, &args)?;
    Ok(VsCodeOpenResult {
        repo_id: repo.id,
        target,
        project_name: project.name,
        task_title,
    })
}

/// Open a linked repo folder (or one file inside it) in a coordinated
/// VS Code window. Project/task context travels as the returned reference
/// (there is no CLI channel for it); the UI shows it as the way back.
pub fn open_in_vscode(
    conn: &Connection,
    repo_id: &str,
    relative_path: Option<&str>,
    line: Option<i64>,
    task_id: Option<&str>,
) -> AppResult<VsCodeOpenResult> {
    open_in_vscode_with(
        conn,
        repo_id,
        relative_path,
        line,
        task_id,
        find_code(),
        &spawn_detached,
    )
}

// ---------- Dev commands (consent-gated, argv-only execution) ----------

use crate::core::build::{
    parse_dev_command, DevCommand, DevCommandRun, DEFAULT_TIMEOUT_SECONDS,
    MAX_STORED_OUTPUT_CHARS,
};
use crate::core::domain::{new_id, now_ms};

/// Maximum bytes captured per stream during one dev-command run.
pub const DEV_MAX_OUTPUT_BYTES: usize = 256 * 1024;
/// Default number of run-history rows returned.
pub const DEFAULT_RUN_HISTORY_LIMIT: i64 = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DevCommandResult {
    pub run_id: String,
    pub exit_code: Option<i64>,
    pub timed_out: bool,
    pub truncated: bool,
    pub output: String,
    pub duration_ms: i64,
}

fn require_live_dev_command(conn: &Connection, id: &str) -> AppResult<DevCommand> {
    repositories::get_dev_command(conn, id)?
        .filter(|c| c.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "dev command not found"))
}

/// Store a dev command for a repo. The command string is parsed now (shell
/// operators refused) and again at run time; nothing executes here.
pub fn create_dev_command(
    conn: &Connection,
    project_id: &str,
    repo_id: &str,
    name: &str,
    command: &str,
    working_dir: &str,
    timeout_seconds: Option<i64>,
) -> AppResult<DevCommand> {
    require_project(conn, project_id)?;
    let repo = require_live_repo(conn, repo_id)?;
    if repo.project_id != project_id {
        return Err(AppError::new(
            ErrorKind::Validation,
            "repository does not belong to this project",
        ));
    }
    let stored = DevCommand::new(
        project_id,
        repo_id,
        name,
        command,
        working_dir,
        timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS),
    )?;
    stored.validate()?;
    repositories::create_dev_command(conn, &stored)?;
    Ok(stored)
}

pub fn list_dev_commands(conn: &Connection, project_id: &str) -> AppResult<Vec<DevCommand>> {
    require_project(conn, project_id)?;
    repositories::list_dev_commands(conn, project_id)
}

pub fn delete_dev_command(conn: &Connection, command_id: &str) -> AppResult<()> {
    require_live_dev_command(conn, command_id)?;
    repositories::soft_delete_dev_command(conn, command_id)
}

fn truncate_chars(text: &str, max_chars: usize) -> (String, bool) {
    if text.chars().count() <= max_chars {
        return (text.to_string(), false);
    }
    (text.chars().take(max_chars).collect(), true)
}

/// Execute one stored dev command. The frontend consent dialog is the human
/// gate; this function is the only execution path and re-validates
/// everything: argv parsing, repo liveness, working-dir confinement,
/// timeout, and output caps. Every attempt that reaches the spawn/records
/// a `dev_command_run` row, including a program that cannot start.
pub fn run_dev_command(conn: &Connection, command_id: &str) -> AppResult<DevCommandResult> {
    let command = require_live_dev_command(conn, command_id)?;
    let repo = require_live_repo(conn, &command.repo_id)?;
    let argv = parse_dev_command(&command.command)?;
    let repo_dir = live_repo_dir(&repo)?;
    let cwd = if command.working_dir.is_empty() {
        repo_dir.clone()
    } else {
        let resolved = files::resolve_under_root(&repo_dir, &command.working_dir)?;
        if !resolved.is_dir() {
            return Err(AppError::new(
                ErrorKind::NotFound,
                format!(
                    "dev command working folder does not exist in the repository: {}",
                    command.working_dir
                ),
            ));
        }
        resolved
    };

    let started_at = now_ms();
    let (exit_code, timed_out, captured_truncated, output) =
        match run_capped(
            &argv[0],
            &argv[1..],
            &cwd,
            Duration::from_secs(command.timeout_seconds.max(1) as u64),
            DEV_MAX_OUTPUT_BYTES,
        ) {
            Ok(captured) => {
                let combined = if captured.stderr.is_empty() {
                    captured.stdout.clone()
                } else if captured.stdout.is_empty() {
                    captured.stderr.clone()
                } else {
                    format!("{}\n[stderr]\n{}", captured.stdout, captured.stderr)
                };
                (
                    captured.exit_code.map(i64::from),
                    captured.timed_out,
                    captured.truncated,
                    combined,
                )
            }
            Err(e) if matches!(e.kind, ErrorKind::IntegrationUnavailable | ErrorKind::Io) => {
                // Could not start (e.g. program not on PATH): record the attempt.
                (None, false, false, e.message.clone())
            }
            Err(e) => return Err(e),
        };
    let finished_at = now_ms();
    let (stored_output, char_truncated) = truncate_chars(&output, MAX_STORED_OUTPUT_CHARS);
    let run = DevCommandRun {
        id: new_id(),
        command_id: command.id.clone(),
        started_at,
        finished_at,
        exit_code,
        timed_out,
        truncated: captured_truncated || char_truncated,
        output: stored_output.clone(),
        created_at: finished_at,
        revision: 0,
    };
    repositories::create_dev_command_run(conn, &run)?;
    Ok(DevCommandResult {
        run_id: run.id,
        exit_code: run.exit_code,
        timed_out: run.timed_out,
        truncated: run.truncated,
        output: stored_output,
        duration_ms: (finished_at - started_at).max(0),
    })
}

pub fn list_dev_command_runs(
    conn: &Connection,
    command_id: &str,
    limit: Option<i64>,
) -> AppResult<Vec<DevCommandRun>> {
    // The command row must exist (history of a deleted command stays readable
    // through its id, matching soft-delete visibility elsewhere is avoided:
    // a wholly unknown id is NotFound).
    repositories::get_dev_command(conn, command_id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "dev command not found"))?;
    let bounded = limit.unwrap_or(DEFAULT_RUN_HISTORY_LIMIT).clamp(1, 50);
    repositories::list_dev_command_runs(conn, command_id, bounded)
}

// ---------- Commit-to-task links ----------

use crate::core::build::{
    suggest_commit_tasks, CommitLink, CommitSuggestion, MatchRule, SuggestionTask,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitLinkInfo {
    pub id: String,
    pub repo_id: String,
    pub task_id: String,
    pub task_title: Option<String>,
    pub commit_hash: String,
    pub subject: String,
    pub matched_by: MatchRule,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitSuggestionInfo {
    pub commit_hash: String,
    pub subject: String,
    pub task_id: String,
    pub task_title: String,
    pub matched_by: MatchRule,
}

fn task_title_of(conn: &Connection, task_id: &str) -> AppResult<Option<String>> {
    Ok(repositories::get_task(conn, task_id)?
        .filter(|t| t.deleted_at.is_none())
        .map(|t| t.title))
}

fn link_info(conn: &Connection, link: &CommitLink) -> AppResult<CommitLinkInfo> {
    Ok(CommitLinkInfo {
        id: link.id.clone(),
        repo_id: link.repo_id.clone(),
        task_id: link.task_id.clone(),
        task_title: task_title_of(conn, &link.task_id)?,
        commit_hash: link.commit_hash.clone(),
        subject: link.subject.clone(),
        matched_by: link.matched_by,
        created_at: link.created_at,
        updated_at: link.updated_at,
        deleted_at: link.deleted_at,
        revision: link.revision,
    })
}

/// Link one commit to one task of the repo's project. Duplicates (live) are
/// a Conflict; the task must be live and in the same project.
pub fn link_commit_to_task(
    conn: &Connection,
    repo_id: &str,
    commit_hash: &str,
    task_id: &str,
    subject: &str,
    matched_by: MatchRule,
) -> AppResult<CommitLinkInfo> {
    let repo = require_live_repo(conn, repo_id)?;
    require_project_task(conn, &repo.project_id, Some(task_id))?;
    let link = CommitLink::new(repo_id, task_id, commit_hash, subject, matched_by)?;
    if repositories::find_live_commit_link(conn, repo_id, &link.commit_hash, task_id)?.is_some() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "this commit is already linked to that task",
        ));
    }
    repositories::create_commit_link(conn, &link)?;
    link_info(conn, &link)
}

pub fn list_commit_links(conn: &Connection, repo_id: &str) -> AppResult<Vec<CommitLinkInfo>> {
    require_live_repo(conn, repo_id)?;
    let links = repositories::list_commit_links(conn, repo_id)?;
    links.iter().map(|l| link_info(conn, l)).collect()
}

pub fn unlink_commit(conn: &Connection, link_id: &str) -> AppResult<()> {
    repositories::get_commit_link(conn, link_id)?
        .filter(|l| l.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "commit link not found"))?;
    repositories::soft_delete_commit_link(conn, link_id)
}

/// Suggest commit↔task pairs under one explicit user-chosen rule, excluding
/// pairs that are already linked. Suggestions never create links; the
/// caller confirms each one through [`link_commit_to_task`].
pub fn suggest_commit_links(
    conn: &Connection,
    repo_id: &str,
    rule: MatchRule,
) -> AppResult<Vec<CommitSuggestionInfo>> {
    let repo = require_live_repo(conn, repo_id)?;
    if rule == MatchRule::Manual {
        return Ok(Vec::new());
    }
    let status = get_git_status(conn, repo_id)?;
    let tasks: Vec<SuggestionTask> = repositories::list_tasks(conn, &repo.project_id)?
        .into_iter()
        .filter(|t| t.deleted_at.is_none())
        .map(|t| SuggestionTask {
            id: t.id,
            title: t.title,
        })
        .collect();
    let titles: std::collections::HashMap<&str, &str> = tasks
        .iter()
        .map(|t| (t.id.as_str(), t.title.as_str()))
        .collect();
    let subjects: std::collections::HashMap<&str, &str> = status
        .commits
        .iter()
        .map(|c| (c.hash.as_str(), c.subject.as_str()))
        .collect();

    let suggestions = suggest_commit_tasks(&status.commits, &tasks, rule);
    let mut out: Vec<CommitSuggestionInfo> = Vec::new();
    for s in suggestions {
        let CommitSuggestion {
            commit_hash,
            task_id,
            matched_by,
        } = s;
        if repositories::find_live_commit_link(conn, repo_id, &commit_hash, &task_id)?.is_some() {
            continue;
        }
        out.push(CommitSuggestionInfo {
            subject: subjects.get(commit_hash.as_str()).unwrap_or(&"").to_string(),
            task_title: titles.get(task_id.as_str()).unwrap_or(&"").to_string(),
            commit_hash,
            task_id,
            matched_by,
        });
    }
    Ok(out)
}

// ---------- Issue tracker ----------

use crate::core::build::{BuildIssue, IssueStatus, Severity};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildIssueInfo {
    pub id: String,
    pub project_id: String,
    pub repo_id: Option<String>,
    pub task_id: Option<String>,
    pub task_title: Option<String>,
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

fn issue_info(conn: &Connection, issue: &BuildIssue) -> AppResult<BuildIssueInfo> {
    Ok(BuildIssueInfo {
        id: issue.id.clone(),
        project_id: issue.project_id.clone(),
        repo_id: issue.repo_id.clone(),
        task_id: issue.task_id.clone(),
        task_title: match &issue.task_id {
            Some(tid) => task_title_of(conn, tid)?,
            None => None,
        },
        title: issue.title.clone(),
        body: issue.body.clone(),
        severity: issue.severity,
        status: issue.status,
        environment: issue.environment.clone(),
        created_at: issue.created_at,
        updated_at: issue.updated_at,
        deleted_at: issue.deleted_at,
        revision: issue.revision,
    })
}

fn require_project_repo(
    conn: &Connection,
    project_id: &str,
    repo_id: Option<&str>,
) -> AppResult<()> {
    if let Some(rid) = repo_id {
        let repo = require_live_repo(conn, rid)?;
        if repo.project_id != project_id {
            return Err(AppError::new(
                ErrorKind::Validation,
                "repository does not belong to this project",
            ));
        }
    }
    Ok(())
}

/// Create an issue. Optional repo/task must be live and belong to the same
/// project; refusals write nothing.
pub fn create_build_issue(
    conn: &Connection,
    project_id: &str,
    repo_id: Option<&str>,
    task_id: Option<&str>,
    title: &str,
    body: &str,
    severity: Severity,
    environment: &str,
) -> AppResult<BuildIssueInfo> {
    require_project(conn, project_id)?;
    require_project_repo(conn, project_id, repo_id)?;
    require_project_task(conn, project_id, task_id)?;
    let issue = BuildIssue::new(
        project_id,
        repo_id.map(|s| s.to_string()),
        task_id.map(|s| s.to_string()),
        title,
        body,
        severity,
        environment,
    )?;
    issue.validate()?;
    repositories::create_build_issue(conn, &issue)?;
    issue_info(conn, &issue)
}

pub fn list_build_issues(
    conn: &Connection,
    project_id: &str,
    status: Option<IssueStatus>,
) -> AppResult<Vec<BuildIssueInfo>> {
    require_project(conn, project_id)?;
    let issues = repositories::list_build_issues(conn, project_id, status)?;
    issues.iter().map(|i| issue_info(conn, i)).collect()
}

pub fn set_build_issue_status(
    conn: &Connection,
    issue_id: &str,
    status: IssueStatus,
) -> AppResult<BuildIssueInfo> {
    let updated = repositories::set_build_issue_status(conn, issue_id, status)?;
    issue_info(conn, &updated)
}

pub fn delete_build_issue(conn: &Connection, issue_id: &str) -> AppResult<()> {
    repositories::get_build_issue(conn, issue_id)?
        .filter(|i| i.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "issue not found"))?;
    repositories::soft_delete_build_issue(conn, issue_id)
}

// ---------- Release tracker ----------

use crate::core::build::{
    parse_release_checks, serialize_release_checks, BuildRelease, ReleaseCheck, ReleaseStatus,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildReleaseInfo {
    pub id: String,
    pub project_id: String,
    pub repo_id: Option<String>,
    pub version: String,
    pub status: ReleaseStatus,
    pub notes: String,
    pub known_issues: String,
    pub checks: Vec<ReleaseCheck>,
    pub released_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

fn release_info(release: &BuildRelease) -> BuildReleaseInfo {
    BuildReleaseInfo {
        id: release.id.clone(),
        project_id: release.project_id.clone(),
        repo_id: release.repo_id.clone(),
        version: release.version.clone(),
        status: release.status,
        notes: release.notes.clone(),
        known_issues: release.known_issues.clone(),
        // Rows are validated on write; a corrupt stored value (direct SQL
        // only) displays as no checks rather than breaking the list.
        checks: parse_release_checks(&release.checks_json).unwrap_or_default(),
        released_at: release.released_at,
        created_at: release.created_at,
        updated_at: release.updated_at,
        deleted_at: release.deleted_at,
        revision: release.revision,
    }
}

pub fn create_build_release(
    conn: &Connection,
    project_id: &str,
    repo_id: Option<&str>,
    version: &str,
    notes: &str,
    known_issues: &str,
) -> AppResult<BuildReleaseInfo> {
    require_project(conn, project_id)?;
    require_project_repo(conn, project_id, repo_id)?;
    let release = BuildRelease::new(
        project_id,
        repo_id.map(|s| s.to_string()),
        version,
        notes,
        known_issues,
    )?;
    release.validate()?;
    repositories::create_build_release(conn, &release)?;
    Ok(release_info(&release))
}

pub fn list_build_releases(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<BuildReleaseInfo>> {
    require_project(conn, project_id)?;
    let releases = repositories::list_build_releases(conn, project_id)?;
    Ok(releases.iter().map(release_info).collect())
}

/// Update status + release checks together (the UI edits both from the same
/// panel). `released_at` is stamped the first time a release becomes
/// Released, kept when Archived, and cleared when back to Planned.
pub fn update_build_release(
    conn: &Connection,
    release_id: &str,
    status: ReleaseStatus,
    checks: &[ReleaseCheck],
) -> AppResult<BuildReleaseInfo> {
    let checks_json = serialize_release_checks(checks)?;
    let existing = repositories::get_build_release(conn, release_id)?
        .filter(|r| r.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "release not found"))?;
    let released_at = match status {
        ReleaseStatus::Released => Some(existing.released_at.unwrap_or_else(now_ms)),
        ReleaseStatus::Planned => None,
        ReleaseStatus::Archived => existing.released_at,
    };
    let updated =
        repositories::update_build_release(conn, release_id, status, &checks_json, released_at)?;
    Ok(release_info(&updated))
}

pub fn delete_build_release(conn: &Connection, release_id: &str) -> AppResult<()> {
    repositories::get_build_release(conn, release_id)?
        .filter(|r| r.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "release not found"))?;
    repositories::soft_delete_build_release(conn, release_id)
}

// ---------- Snippets + environment notes ----------

use crate::core::build::{BuildSnippet, EnvNote};

pub fn create_build_snippet(
    conn: &Connection,
    project_id: &str,
    repo_id: Option<&str>,
    title: &str,
    language: &str,
    code: &str,
    source_ref: &str,
) -> AppResult<BuildSnippet> {
    require_project(conn, project_id)?;
    require_project_repo(conn, project_id, repo_id)?;
    let snippet = BuildSnippet::new(
        project_id,
        repo_id.map(|s| s.to_string()),
        title,
        language,
        code,
        source_ref,
    )?;
    snippet.validate()?;
    repositories::create_build_snippet(conn, &snippet)?;
    Ok(snippet)
}

pub fn list_build_snippets(conn: &Connection, project_id: &str) -> AppResult<Vec<BuildSnippet>> {
    require_project(conn, project_id)?;
    repositories::list_build_snippets(conn, project_id)
}

pub fn delete_build_snippet(conn: &Connection, snippet_id: &str) -> AppResult<()> {
    repositories::get_build_snippet(conn, snippet_id)?
        .filter(|s| s.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "snippet not found"))?;
    repositories::soft_delete_build_snippet(conn, snippet_id)
}

pub fn create_env_note(
    conn: &Connection,
    project_id: &str,
    repo_id: Option<&str>,
    title: &str,
    body: &str,
) -> AppResult<EnvNote> {
    require_project(conn, project_id)?;
    require_project_repo(conn, project_id, repo_id)?;
    let note = EnvNote::new(project_id, repo_id.map(|s| s.to_string()), title, body)?;
    note.validate()?;
    repositories::create_env_note(conn, &note)?;
    Ok(note)
}

pub fn list_env_notes(conn: &Connection, project_id: &str) -> AppResult<Vec<EnvNote>> {
    require_project(conn, project_id)?;
    repositories::list_env_notes(conn, project_id)
}

pub fn delete_env_note(conn: &Connection, note_id: &str) -> AppResult<()> {
    repositories::get_env_note(conn, note_id)?
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "environment note not found"))?;
    repositories::soft_delete_env_note(conn, note_id)
}

// ---------- Repo files (code surface, BN-1) ----------

use crate::core::build::{repo_path_is_heavy, MAX_REPO_FILE_ENTRIES};
use std::path::Path as StdPath;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoFileEntry {
    pub path: String,
    pub name: String,
    pub size_bytes: i64,
    pub mtime: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoFileList {
    pub repo_id: String,
    pub files: Vec<RepoFileEntry>,
    pub dirs: Vec<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoFileContent {
    pub repo_id: String,
    pub path: String,
    pub name: String,
    pub content: String,
    pub size_bytes: i64,
    pub mtime: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoFileInfo {
    pub repo_id: String,
    pub path: String,
    pub name: String,
    pub exists: bool,
    pub size_bytes: Option<i64>,
    pub mtime: Option<i64>,
}

fn file_name_of(relative_path: &str) -> String {
    StdPath::new(relative_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| relative_path.to_string())
}

fn scan_repo_dirs(root: &Path, current: &Path, prefix: &str, out: &mut Vec<String>, cap: usize) {
    if out.len() >= cap {
        return;
    }
    let Ok(entries) = std::fs::read_dir(current) else {
        return;
    };
    let mut subdirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if repo_path_is_heavy(&rel) {
            continue;
        }
        subdirs.push((rel, entry.path()));
    }
    subdirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (rel, path) in subdirs {
        if out.len() >= cap {
            break;
        }
        out.push(rel.clone());
        scan_repo_dirs(root, &path, &rel, out, cap);
    }
}

/// List repo files for the tree/quick-open: the filesystem scan (dot-dirs
/// and symlinks skipped there), heavy build/dependency dirs filtered,
/// capped at [`MAX_REPO_FILE_ENTRIES`] with an honest `truncated` flag.
/// Also returns visible subdirectories so newly created empty folders appear.
pub fn list_repo_files(conn: &Connection, repo_id: &str) -> AppResult<RepoFileList> {
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let scanned = files::scan_project(&dir)?;
    let filtered: Vec<RepoFileEntry> = scanned
        .into_iter()
        .filter(|e| !repo_path_is_heavy(&e.relative_path))
        .map(|e| RepoFileEntry {
            path: e.relative_path,
            name: e.name,
            size_bytes: e.size_bytes,
            mtime: e.mtime,
        })
        .collect();
    let truncated = filtered.len() > MAX_REPO_FILE_ENTRIES;
    let files: Vec<RepoFileEntry> = filtered.into_iter().take(MAX_REPO_FILE_ENTRIES).collect();
    let mut dirs = Vec::new();
    scan_repo_dirs(&dir, &dir, "", &mut dirs, MAX_REPO_FILE_ENTRIES);
    Ok(RepoFileList {
        repo_id: repo.id,
        files,
        dirs,
        truncated,
    })
}

/// Read one repo file for the editor surface. Same guards as the Create
/// editors: UTF-8 only, 2 MiB cap, path confined to the repo root.
pub fn read_repo_file(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
) -> AppResult<RepoFileContent> {
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let (content, stat) = files::read_text_file(&dir, relative_path)?;
    Ok(RepoFileContent {
        repo_id: repo.id,
        path: relative_path.to_string(),
        name: file_name_of(relative_path),
        content,
        size_bytes: stat.size_bytes,
        mtime: stat.mtime,
    })
}

/// File facts for tab titles/session restore; `exists=false` (never an
/// error) when the file vanished, so the surface can show a missing state.
pub fn get_repo_file_info(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
) -> AppResult<RepoFileInfo> {
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let stat = files::stat_under_root(&dir, relative_path)?;
    Ok(RepoFileInfo {
        repo_id: repo.id,
        path: relative_path.to_string(),
        name: file_name_of(relative_path),
        exists: stat.is_some(),
        size_bytes: stat.map(|s| s.size_bytes),
        mtime: stat.map(|s| s.mtime),
    })
}

/// Save editor text back to a repo file. When the caller passes the
/// mtime/size it read, a changed-or-missing file is a Conflict and nothing
/// is written (no silent overwrite, no silent recreate). Writes are atomic
/// (sibling temp + rename) via the files service.
pub fn save_repo_file(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
    content: &str,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
) -> AppResult<RepoFileContent> {
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    if expected_mtime.is_some() || expected_size.is_some() {
        let current = files::stat_under_root(&dir, relative_path)?;
        let conflict = match &current {
            None => true,
            Some(stat) => {
                expected_mtime.is_some_and(|m| m != stat.mtime)
                    || expected_size.is_some_and(|s| s != stat.size_bytes)
            }
        };
        if conflict {
            return Err(AppError::new(
                ErrorKind::Conflict,
                "the file changed on disk since it was opened; reload it before saving",
            ));
        }
    }
    let stat = files::write_text_file(&dir, relative_path, content, expected_mtime)?;
    Ok(RepoFileContent {
        repo_id: repo.id,
        path: relative_path.to_string(),
        name: file_name_of(relative_path),
        content: content.to_string(),
        size_bytes: stat.size_bytes,
        mtime: stat.mtime,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoDiff {
    pub repo_id: String,
    pub staged: bool,
    pub truncated: bool,
    pub files: Vec<crate::core::build::ParsedDiffFile>,
}

/// Working-tree (or `--cached` staged) diff for one repo file or the whole
/// repo, via fixed-argv `git diff`. Read-only; output capped by the git
/// runner and flagged when truncated.
pub fn get_repo_diff(
    conn: &Connection,
    repo_id: &str,
    relative_path: Option<&str>,
    staged: bool,
) -> AppResult<RepoDiff> {
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    if let Some(rel) = relative_path {
        crate::core::domain::validate_relative_path(rel)?;
    }
    let mut args: Vec<String> = vec![
        "diff".to_string(),
        "--no-color".to_string(),
        "-U3".to_string(),
    ];
    if staged {
        args.push("--cached".to_string());
    }
    if let Some(rel) = relative_path {
        args.push("--".to_string());
        args.push(rel.to_string());
    }
    let captured = run_capped("git", &args, &dir, GIT_TIMEOUT, GIT_MAX_OUTPUT_BYTES)?;
    if captured.timed_out {
        return Err(AppError::new(ErrorKind::Io, "git diff timed out"));
    }
    if captured.exit_code != Some(0) {
        let detail = first_line(&captured.stderr);
        let message = if detail.is_empty() {
            "git diff could not read this repository".to_string()
        } else {
            format!("git diff could not read this repository: {detail}")
        };
        return Err(AppError::new(ErrorKind::Io, message));
    }
    Ok(RepoDiff {
        repo_id: repo.id,
        staged,
        truncated: captured.truncated,
        files: crate::core::build::parse_unified_diff(&captured.stdout),
    })
}

// ---------- Build editor settings (BN-3) ----------

use serde::Deserialize;

pub const BUILD_EDITOR_SETTINGS_KEY: &str = "build.editor.settings.v1";
pub const MIN_EDITOR_FONT_SIZE: i64 = 10;
pub const MAX_EDITOR_FONT_SIZE: i64 = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildEditorSettings {
    pub word_wrap: bool,
    pub font_size: i64,
    pub tab_size: i64,
    pub auto_close: bool,
    pub format_on_save_command_id: Option<String>,
}

impl Default for BuildEditorSettings {
    fn default() -> Self {
        Self {
            word_wrap: false,
            font_size: 13,
            tab_size: 2,
            auto_close: true,
            format_on_save_command_id: None,
        }
    }
}

fn sanitize_editor_settings(mut s: BuildEditorSettings) -> BuildEditorSettings {
    let defaults = BuildEditorSettings::default();
    if !(MIN_EDITOR_FONT_SIZE..=MAX_EDITOR_FONT_SIZE).contains(&s.font_size) {
        s.font_size = defaults.font_size;
    }
    if ![2, 4, 8].contains(&s.tab_size) {
        s.tab_size = defaults.tab_size;
    }
    s
}

/// Stored editor settings, or defaults when unset/corrupt (never an error:
/// a corrupt value falls back field-wise to defaults).
pub fn get_build_editor_settings(conn: &Connection) -> AppResult<BuildEditorSettings> {
    let Some(raw) = repositories::get_setting(conn, BUILD_EDITOR_SETTINGS_KEY)? else {
        return Ok(BuildEditorSettings::default());
    };
    let parsed: BuildEditorSettings = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Ok(BuildEditorSettings::default()),
    };
    Ok(sanitize_editor_settings(parsed))
}

pub fn set_build_editor_settings(
    conn: &Connection,
    settings: &BuildEditorSettings,
) -> AppResult<BuildEditorSettings> {
    if !(MIN_EDITOR_FONT_SIZE..=MAX_EDITOR_FONT_SIZE).contains(&settings.font_size) {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "editor font size must be between {MIN_EDITOR_FONT_SIZE} and {MAX_EDITOR_FONT_SIZE}"
            ),
        ));
    }
    if ![2, 4, 8].contains(&settings.tab_size) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "editor tab size must be 2, 4, or 8",
        ));
    }
    if let Some(id) = &settings.format_on_save_command_id {
        repositories::get_dev_command(conn, id)?
            .filter(|c| c.deleted_at.is_none())
            .ok_or_else(|| {
                AppError::new(ErrorKind::NotFound, "format-on-save dev command not found")
            })?;
    }
    let json = serde_json::to_string(settings)?;
    repositories::set_setting(conn, BUILD_EDITOR_SETTINGS_KEY, &json)?;
    Ok(settings.clone())
}

// ---------- Git blame + repo text search (BN-7) ----------

use crate::core::build::{find_text_match_column, parse_git_blame, BlameLine};

pub const DEFAULT_BLAME_MAX_LINES: i64 = 2000;
pub const MAX_BLAME_LINES: i64 = 5000;
pub const MAX_SEARCH_FILE_BYTES: i64 = 512 * 1024;
pub const DEFAULT_SEARCH_HIT_LIMIT: usize = 200;
pub const MAX_SEARCH_HIT_LIMIT: usize = 500;
pub const MAX_SEARCH_QUERY_CHARS: usize = 200;
const MAX_SEARCH_LINE_CHARS: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoFileBlame {
    pub repo_id: String,
    pub path: String,
    pub lines: Vec<BlameLine>,
    pub truncated: bool,
}

/// Read-only per-line `git blame --porcelain` for one repo file (X7).
/// Capped to `max_lines` (default 2000, max 5000) and confined to the repo.
pub fn get_repo_file_blame(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
    max_lines: Option<i64>,
) -> AppResult<RepoFileBlame> {
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    crate::core::domain::validate_relative_path(relative_path)?;
    if files::stat_under_root(&dir, relative_path)?.is_none() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("file not found in repository: {relative_path}"),
        ));
    }
    let (content, _) = files::read_text_file(&dir, relative_path)?;
    let total_lines = content.lines().count() as i64;
    if total_lines == 0 {
        return Ok(RepoFileBlame {
            repo_id: repo.id,
            path: relative_path.to_string(),
            lines: Vec::new(),
            truncated: false,
        });
    }
    let cap = max_lines.unwrap_or(DEFAULT_BLAME_MAX_LINES).clamp(1, MAX_BLAME_LINES);
    let mut args: Vec<String> = vec!["blame".to_string(), "--porcelain".to_string()];
    let capped = total_lines > cap;
    if capped {
        args.push("-L".to_string());
        args.push(format!("1,{cap}"));
    }
    args.push("--".to_string());
    args.push(relative_path.to_string());

    let captured = run_capped("git", &args, &dir, GIT_TIMEOUT, GIT_MAX_OUTPUT_BYTES)?;
    if captured.timed_out {
        return Err(AppError::new(ErrorKind::Io, "git blame timed out"));
    }
    if captured.exit_code != Some(0) {
        let detail = first_line(&captured.stderr);
        let message = if detail.is_empty() {
            "git blame could not read this file".to_string()
        } else {
            format!("git blame could not read this file: {detail}")
        };
        return Err(AppError::new(ErrorKind::Io, message));
    }
    Ok(RepoFileBlame {
        repo_id: repo.id,
        path: relative_path.to_string(),
        lines: parse_git_blame(&captured.stdout),
        truncated: capped || captured.truncated,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoSearchHit {
    pub path: String,
    pub line: i64,
    pub col: i64,
    pub line_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoSearchResult {
    pub repo_id: String,
    pub query: String,
    pub hits: Vec<RepoSearchHit>,
    pub truncated: bool,
    pub files_scanned: i64,
    pub files_skipped: i64,
}

/// Capped literal / whole-word search across a linked repository's non-heavy
/// text files (X9 find-references-lite). No index DB, no regex engine.
pub fn search_repo_files(
    conn: &Connection,
    repo_id: &str,
    query: &str,
    whole_word: bool,
    case_sensitive: bool,
    limit: Option<usize>,
) -> AppResult<RepoSearchResult> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "search query cannot be empty",
        ));
    }
    if trimmed.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("search query exceeds {MAX_SEARCH_QUERY_CHARS} characters"),
        ));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') || trimmed.contains('\0') {
        return Err(AppError::new(
            ErrorKind::Validation,
            "search query must be a single line",
        ));
    }
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let list = list_repo_files(conn, &repo.id)?;
    let cap = limit.unwrap_or(DEFAULT_SEARCH_HIT_LIMIT).clamp(1, MAX_SEARCH_HIT_LIMIT);

    let mut hits: Vec<RepoSearchHit> = Vec::new();
    let mut files_scanned: i64 = 0;
    let mut files_skipped: i64 = 0;
    let mut hit_cap_reached = false;

    'outer: for entry in &list.files {
        if entry.size_bytes > MAX_SEARCH_FILE_BYTES {
            files_skipped += 1;
            continue;
        }
        let Ok((content, _)) = files::read_text_file(&dir, &entry.path) else {
            files_skipped += 1;
            continue;
        };
        files_scanned += 1;
        for (idx, line) in content.lines().enumerate() {
            if let Some(col) = find_text_match_column(line, trimmed, whole_word, case_sensitive) {
                if hits.len() >= cap {
                    hit_cap_reached = true;
                    break 'outer;
                }
                hits.push(RepoSearchHit {
                    path: entry.path.clone(),
                    line: (idx + 1) as i64,
                    col: col as i64,
                    line_text: crate::core::build::truncate_chars(
                        line.trim(),
                        MAX_SEARCH_LINE_CHARS,
                    ),
                });
            }
        }
    }

    Ok(RepoSearchResult {
        repo_id: repo.id,
        query: trimmed.to_string(),
        hits,
        truncated: hit_cap_reached || list.truncated,
        files_scanned,
        files_skipped,
    })
}

// ---------- Async dev command runs (BN-8, N5) ----------

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_FINISHED_DEV_JOBS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DevRunSnapshot {
    pub job_id: String,
    pub command_id: String,
    pub repo_id: String,
    pub command_name: String,
    pub status: String,
    pub running: bool,
    pub exit_code: Option<i64>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub truncated: bool,
    pub output: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub duration_ms: i64,
    pub run_id: Option<String>,
}

struct DevJobInner {
    status: String,
    running: bool,
    exit_code: Option<i64>,
    timed_out: bool,
    cancelled: bool,
    truncated: bool,
    output_bytes: Vec<u8>,
    finished_at: Option<i64>,
    run_id: Option<String>,
}

struct DevRunJob {
    job_id: String,
    command_id: String,
    repo_id: String,
    command_name: String,
    started_at: i64,
    cancel_requested: AtomicBool,
    inner: Mutex<DevJobInner>,
}

fn dev_job_registry() -> &'static Mutex<HashMap<String, Arc<DevRunJob>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<DevRunJob>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_inner(job: &DevRunJob) -> std::sync::MutexGuard<'_, DevJobInner> {
    job.inner.lock().unwrap_or_else(|e| e.into_inner())
}

fn append_job_bytes(job: &DevRunJob, chunk: &[u8]) {
    let mut g = lock_inner(job);
    let remaining = DEV_MAX_OUTPUT_BYTES.saturating_sub(g.output_bytes.len());
    if remaining == 0 {
        g.truncated = true;
        return;
    }
    let take = chunk.len().min(remaining);
    g.output_bytes.extend_from_slice(&chunk[..take]);
    if take < chunk.len() {
        g.truncated = true;
    }
}

fn drain_pipe_into_job<R: Read>(mut reader: R, job: Arc<DevRunJob>) {
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => append_job_bytes(&job, &buf[..n]),
            Err(_) => break,
        }
    }
}

fn prune_finished_jobs(map: &mut HashMap<String, Arc<DevRunJob>>) {
    let mut finished: Vec<(i64, String)> = map
        .iter()
        .filter_map(|(id, job)| {
            let g = lock_inner(job);
            if !g.running {
                Some((g.finished_at.unwrap_or(job.started_at), id.clone()))
            } else {
                None
            }
        })
        .collect();
    if finished.len() <= MAX_FINISHED_DEV_JOBS {
        return;
    }
    finished.sort_by_key(|(ts, _)| *ts);
    let drop_count = finished.len() - MAX_FINISHED_DEV_JOBS;
    for (_, id) in finished.into_iter().take(drop_count) {
        map.remove(&id);
    }
}

fn build_job_snapshot(job: &DevRunJob) -> DevRunSnapshot {
    let g = lock_inner(job);
    let end = g.finished_at.unwrap_or_else(now_ms);
    let output = String::from_utf8_lossy(&g.output_bytes).into_owned();
    DevRunSnapshot {
        job_id: job.job_id.clone(),
        command_id: job.command_id.clone(),
        repo_id: job.repo_id.clone(),
        command_name: job.command_name.clone(),
        status: g.status.clone(),
        running: g.running,
        exit_code: g.exit_code,
        timed_out: g.timed_out,
        cancelled: g.cancelled,
        truncated: g.truncated,
        output,
        started_at: job.started_at,
        finished_at: g.finished_at,
        duration_ms: (end - job.started_at).max(0),
        run_id: g.run_id.clone(),
    }
}

/// Persist the completed job's `dev_command_run` row exactly once.
/// Returns `(snapshot, persisted_now)`.
fn maybe_persist_finished_job(
    conn: &Connection,
    job: &DevRunJob,
) -> AppResult<(DevRunSnapshot, bool)> {
    let mut persisted_now = false;
    let to_persist: Option<DevCommandRun> = {
        let g = lock_inner(job);
        if !g.running && g.run_id.is_none() {
            let raw_output = String::from_utf8_lossy(&g.output_bytes);
            let (stored_output, char_truncated) =
                truncate_chars(&raw_output, MAX_STORED_OUTPUT_CHARS);
            let finished_at = g.finished_at.unwrap_or_else(now_ms);
            Some(DevCommandRun {
                id: new_id(),
                command_id: job.command_id.clone(),
                started_at: job.started_at,
                finished_at,
                exit_code: g.exit_code,
                timed_out: g.timed_out,
                truncated: g.truncated || char_truncated,
                output: stored_output,
                created_at: finished_at,
                revision: 0,
            })
        } else {
            None
        }
    };
    if let Some(run) = to_persist {
        repositories::create_dev_command_run(conn, &run)?;
        let mut g = lock_inner(job);
        if g.run_id.is_none() {
            g.run_id = Some(run.id);
            g.truncated = run.truncated;
            persisted_now = true;
        }
    }
    Ok((build_job_snapshot(job), persisted_now))
}

/// Start a stored dev command asynchronously as a polled job (BN-8, N5).
/// Re-validates command, argv, repo liveness, and working-dir confinement
/// synchronously before spawning anything.
pub fn start_dev_run(conn: &Connection, command_id: &str) -> AppResult<DevRunSnapshot> {
    let command = require_live_dev_command(conn, command_id)?;
    let repo = require_live_repo(conn, &command.repo_id)?;
    let argv = parse_dev_command(&command.command)?;
    let repo_dir = live_repo_dir(&repo)?;
    let cwd = if command.working_dir.is_empty() {
        repo_dir.clone()
    } else {
        let resolved = files::resolve_under_root(&repo_dir, &command.working_dir)?;
        if !resolved.is_dir() {
            return Err(AppError::new(
                ErrorKind::NotFound,
                format!(
                    "dev command working folder does not exist in the repository: {}",
                    command.working_dir
                ),
            ));
        }
        resolved
    };

    let job_id = new_id();
    let started_at = now_ms();
    let timeout = Duration::from_secs(command.timeout_seconds.max(1) as u64);

    let spawn_result = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();

    let mut child = match spawn_result {
        Ok(c) => c,
        Err(e) => {
            let msg = if e.kind() == std::io::ErrorKind::NotFound {
                format!("program not found on PATH: {}", argv[0])
            } else {
                format!("could not run {}: {e}", argv[0])
            };
            let finished_at = now_ms();
            let job = Arc::new(DevRunJob {
                job_id: job_id.clone(),
                command_id: command.id.clone(),
                repo_id: repo.id.clone(),
                command_name: command.name.clone(),
                started_at,
                cancel_requested: AtomicBool::new(false),
                inner: Mutex::new(DevJobInner {
                    status: "failed_to_start".to_string(),
                    running: false,
                    exit_code: None,
                    timed_out: false,
                    cancelled: false,
                    truncated: false,
                    output_bytes: msg.into_bytes(),
                    finished_at: Some(finished_at),
                    run_id: None,
                }),
            });
            let (snapshot, _) = maybe_persist_finished_job(conn, &job)?;
            let mut reg = dev_job_registry().lock().unwrap_or_else(|e| e.into_inner());
            reg.insert(job_id, job);
            prune_finished_jobs(&mut reg);
            return Ok(snapshot);
        }
    };

    let job = Arc::new(DevRunJob {
        job_id: job_id.clone(),
        command_id: command.id.clone(),
        repo_id: repo.id.clone(),
        command_name: command.name.clone(),
        started_at,
        cancel_requested: AtomicBool::new(false),
        inner: Mutex::new(DevJobInner {
            status: "running".to_string(),
            running: true,
            exit_code: None,
            timed_out: false,
            cancelled: false,
            truncated: false,
            output_bytes: Vec::new(),
            finished_at: None,
            run_id: None,
        }),
    });

    {
        let mut reg = dev_job_registry().lock().unwrap_or_else(|e| e.into_inner());
        reg.insert(job_id, Arc::clone(&job));
        prune_finished_jobs(&mut reg);
    }

    let stdout_handle = child.stdout.take().map(|out| {
        let j = Arc::clone(&job);
        std::thread::spawn(move || drain_pipe_into_job(out, j))
    });
    let stderr_handle = child.stderr.take().map(|err| {
        let j = Arc::clone(&job);
        std::thread::spawn(move || drain_pipe_into_job(err, j))
    });

    let waiter_job = Arc::clone(&job);
    std::thread::spawn(move || {
        let deadline = Instant::now() + timeout;
        let mut timed_out = false;
        let mut cancelled = false;
        let exit_code = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code().map(i64::from),
                Ok(None) => {
                    if waiter_job.cancel_requested.load(Ordering::SeqCst) {
                        let _ = child.kill();
                        let _ = child.wait();
                        cancelled = true;
                        break None;
                    }
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        timed_out = true;
                        break None;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break None,
            }
        };
        if let Some(h) = stdout_handle {
            let _ = h.join();
        }
        if let Some(h) = stderr_handle {
            let _ = h.join();
        }
        let finished_at = now_ms();
        let status = if cancelled {
            "cancelled"
        } else if timed_out {
            "timed_out"
        } else {
            "completed"
        };
        let mut g = lock_inner(&waiter_job);
        g.running = false;
        g.exit_code = exit_code;
        g.timed_out = timed_out;
        g.cancelled = cancelled;
        g.status = status.to_string();
        g.finished_at = Some(finished_at);
    });

    Ok(build_job_snapshot(&job))
}

/// Poll an async dev-command job; persists its `dev_command_run` row once
/// upon completion. Returns `(snapshot, persisted_now)`.
pub fn get_dev_run(conn: &Connection, job_id: &str) -> AppResult<(DevRunSnapshot, bool)> {
    let job = {
        let reg = dev_job_registry().lock().unwrap_or_else(|e| e.into_inner());
        reg.get(job_id).cloned()
    }
    .ok_or_else(|| AppError::new(ErrorKind::NotFound, "dev command job not found"))?;
    maybe_persist_finished_job(conn, &job)
}

/// Request cancellation of a running async dev-command job and wait briefly
/// for termination. Persists the run row if finished.
pub fn cancel_dev_run(conn: &Connection, job_id: &str) -> AppResult<(DevRunSnapshot, bool)> {
    let job = {
        let reg = dev_job_registry().lock().unwrap_or_else(|e| e.into_inner());
        reg.get(job_id).cloned()
    }
    .ok_or_else(|| AppError::new(ErrorKind::NotFound, "dev command job not found"))?;
    job.cancel_requested.store(true, Ordering::SeqCst);
    let wait_until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < wait_until {
        if !lock_inner(&job).running {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    maybe_persist_finished_job(conn, &job)
}

// ---------- BI-1: File tree CRUD & repo-wide search/replace ----------

use crate::core::build::{
    path_matches_filter, replace_text_in_content, validate_repo_relative_path,
};

const DEFAULT_REPLACE_FILE_LIMIT: usize = 100;
const MAX_REPLACE_FILE_LIMIT: usize = 300;
const MAX_PREVIEWS_PER_FILE: usize = 12;

/// Create a new UTF-8 file inside a linked repository. Creates missing parent
/// folders inside the repo root and refuses to overwrite an existing path.
pub fn create_repo_file(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
    content: &str,
) -> AppResult<RepoFileContent> {
    let clean = validate_repo_relative_path(relative_path)?;
    if content.len() > files::MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            "initial file content exceeds the 2 MiB text editor limit",
        ));
    }
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    files::create_file_new(&dir, &clean, content)?;
    read_repo_file(conn, &repo.id, &clean)
}

/// Create a new directory inside a linked repository. Refuses `.git`, path
/// escapes, or an already-existing file/directory at the target path.
pub fn create_repo_dir(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
) -> AppResult<String> {
    let clean = validate_repo_relative_path(relative_path)?;
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let target = files::resolve_under_root(&dir, &clean)?;
    if target.exists() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("path already exists: {clean}"),
        ));
    }
    let parent = target
        .parent()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "invalid folder path"))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not create parent folder: {e}")))?;
    let canon_root = dir
        .canonicalize()
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not resolve repo root: {e}")))?;
    let canon_parent = parent
        .canonicalize()
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not resolve parent folder: {e}")))?;
    if !canon_parent.starts_with(&canon_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path escapes the repository root",
        ));
    }
    let folder_name = target
        .file_name()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "invalid folder name"))?;
    let final_path = canon_parent.join(folder_name);
    if final_path.exists() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("path already exists: {clean}"),
        ));
    }
    std::fs::create_dir(&final_path)
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not create folder: {e}")))?;
    Ok(clean)
}

/// Rename or move a file or directory inside the same linked repository.
/// Refuses `.git`, escapes, overwriting an existing destination, or moving a
/// directory into itself.
pub fn rename_repo_path(
    conn: &Connection,
    repo_id: &str,
    from_path: &str,
    to_path: &str,
) -> AppResult<String> {
    let from_clean = validate_repo_relative_path(from_path)?;
    let to_clean = validate_repo_relative_path(to_path)?;
    if from_clean == to_clean {
        return Err(AppError::new(
            ErrorKind::Validation,
            "new path is the same as the current path",
        ));
    }
    if to_clean.starts_with(&format!("{from_clean}/")) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "cannot move a folder inside itself",
        ));
    }
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let src = files::resolve_under_root(&dir, &from_clean)?;
    if !src.exists() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("path not found: {from_clean}"),
        ));
    }
    let dst = files::resolve_under_root(&dir, &to_clean)?;
    if dst.exists() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("target path already exists: {to_clean}"),
        ));
    }
    let parent = dst
        .parent()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "invalid destination path"))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not create destination folder: {e}")))?;
    let canon_root = dir
        .canonicalize()
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not resolve repo root: {e}")))?;
    let canon_parent = parent
        .canonicalize()
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not resolve destination folder: {e}")))?;
    if !canon_parent.starts_with(&canon_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "destination path escapes the repository root",
        ));
    }
    let dst_name = dst
        .file_name()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "invalid destination name"))?;
    let final_dst = canon_parent.join(dst_name);
    if final_dst.exists() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("target path already exists: {to_clean}"),
        ));
    }
    std::fs::rename(&src, &final_dst)
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not rename path: {e}")))?;
    Ok(to_clean)
}

fn collision_free_trash_name(name: &str, trash_dir: &Path) -> String {
    if !trash_dir.join(name).exists() {
        return name.to_string();
    }
    let stem = StdPath::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| name.to_string());
    let ext = StdPath::new(name)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..=9999u32 {
        let candidate = format!("{stem}-{i}{ext}");
        if !trash_dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{stem}-{}{ext}", now_ms())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

/// Move a repo file or directory into `trash_dir` (collision-free; D-011/D-034
/// never permanently erases user files).
pub fn trash_repo_path_to(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
    trash_dir: &Path,
) -> AppResult<String> {
    let clean = validate_repo_relative_path(relative_path)?;
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let src = files::resolve_under_root(&dir, &clean)?;
    if !src.exists() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("path not found: {clean}"),
        ));
    }
    std::fs::create_dir_all(trash_dir)
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not open Trash folder: {e}")))?;
    let name = file_name_of(&clean);
    let final_name = collision_free_trash_name(&name, trash_dir);
    let dest = trash_dir.join(final_name);
    if std::fs::rename(&src, &dest).is_err() {
        if src.is_dir() {
            copy_dir_recursive(&src, &dest)
                .map_err(|e| AppError::new(ErrorKind::Io, format!("could not move folder to Trash: {e}")))?;
            std::fs::remove_dir_all(&src)
                .map_err(|e| AppError::new(ErrorKind::Io, format!("could not remove original folder after Trash copy: {e}")))?;
        } else {
            std::fs::copy(&src, &dest)
                .map_err(|e| AppError::new(ErrorKind::Io, format!("could not move file to Trash: {e}")))?;
            std::fs::remove_file(&src)
                .map_err(|e| AppError::new(ErrorKind::Io, format!("could not remove original file after Trash copy: {e}")))?;
        }
    }
    Ok(dest.to_string_lossy().to_string())
}

/// Move a repo file or directory to the user's `~/.Trash` (D-034).
pub fn trash_repo_path(
    conn: &Connection,
    repo_id: &str,
    relative_path: &str,
) -> AppResult<String> {
    let home = std::env::var("HOME")
        .map_err(|_| AppError::new(ErrorKind::Io, "HOME environment not set"))?;
    trash_repo_path_to(conn, repo_id, relative_path, &StdPath::new(&home).join(".Trash"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoReplaceLinePreview {
    pub line: i64,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoReplaceFilePreview {
    pub path: String,
    pub mtime: i64,
    pub size_bytes: i64,
    pub match_count: i64,
    pub previews: Vec<RepoReplaceLinePreview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoReplacePreview {
    pub repo_id: String,
    pub query: String,
    pub replacement: String,
    pub files: Vec<RepoReplaceFilePreview>,
    pub total_matches: i64,
    pub files_scanned: i64,
    pub files_skipped: i64,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct RepoReplaceTarget {
    pub path: String,
    pub expected_mtime: i64,
    pub expected_size: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoReplaceApplyResult {
    pub repo_id: String,
    pub files_updated: i64,
    pub replacements_applied: i64,
    pub conflicts: Vec<String>,
}

fn validate_replace_query(query: &str, replacement: &str) -> AppResult<()> {
    if query.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "search query cannot be empty",
        ));
    }
    if query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("search query exceeds {MAX_SEARCH_QUERY_CHARS} characters"),
        ));
    }
    if query.contains('\n') || query.contains('\r') || query.contains('\0') {
        return Err(AppError::new(
            ErrorKind::Validation,
            "search query must be a single line",
        ));
    }
    if replacement.chars().count() > MAX_SEARCH_QUERY_CHARS * 4 {
        return Err(AppError::new(
            ErrorKind::Validation,
            "replacement text is too long",
        ));
    }
    if replacement.contains('\0') {
        return Err(AppError::new(
            ErrorKind::Validation,
            "replacement cannot contain null bytes",
        ));
    }
    Ok(())
}

/// Dry-run repo-wide literal search & replace. Touches nothing on disk and
/// records each matching file's `(mtime, size_bytes)` for conflict-checked apply.
#[allow(clippy::too_many_arguments)]
pub fn preview_replace_in_repo(
    conn: &Connection,
    repo_id: &str,
    query: &str,
    replacement: &str,
    whole_word: bool,
    case_sensitive: bool,
    path_filter: Option<&str>,
    max_files: Option<usize>,
) -> AppResult<RepoReplacePreview> {
    validate_replace_query(query, replacement)?;
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;
    let list = list_repo_files(conn, &repo.id)?;
    let cap = max_files
        .unwrap_or(DEFAULT_REPLACE_FILE_LIMIT)
        .clamp(1, MAX_REPLACE_FILE_LIMIT);

    let mut matching_files = Vec::new();
    let mut total_matches: i64 = 0;
    let mut files_scanned: i64 = 0;
    let mut files_skipped: i64 = 0;
    let mut cap_hit = false;

    for entry in &list.files {
        if !path_matches_filter(&entry.path, path_filter) {
            continue;
        }
        if entry.size_bytes > MAX_SEARCH_FILE_BYTES {
            files_skipped += 1;
            continue;
        }
        let Ok((content, stat)) = files::read_text_file(&dir, &entry.path) else {
            files_skipped += 1;
            continue;
        };
        files_scanned += 1;
        let (_updated, count, line_previews) = replace_text_in_content(
            &content,
            query,
            replacement,
            whole_word,
            case_sensitive,
            MAX_PREVIEWS_PER_FILE,
        );
        if count > 0 {
            if matching_files.len() >= cap {
                cap_hit = true;
                break;
            }
            total_matches += count as i64;
            matching_files.push(RepoReplaceFilePreview {
                path: entry.path.clone(),
                mtime: stat.mtime,
                size_bytes: stat.size_bytes,
                match_count: count as i64,
                previews: line_previews
                    .into_iter()
                    .map(|(line, before, after)| RepoReplaceLinePreview { line, before, after })
                    .collect(),
            });
        }
    }

    Ok(RepoReplacePreview {
        repo_id: repo.id,
        query: query.to_string(),
        replacement: replacement.to_string(),
        files: matching_files,
        total_matches,
        files_scanned,
        files_skipped,
        truncated: cap_hit || list.truncated,
    })
}

/// Apply a previewed repo-wide replacement to explicitly chosen targets.
/// Each file is stat-checked against `(expected_mtime, expected_size)` before
/// writing; externally changed files are skipped and reported in `conflicts`.
pub fn apply_replace_in_repo(
    conn: &Connection,
    repo_id: &str,
    query: &str,
    replacement: &str,
    whole_word: bool,
    case_sensitive: bool,
    targets: &[RepoReplaceTarget],
) -> AppResult<RepoReplaceApplyResult> {
    validate_replace_query(query, replacement)?;
    if targets.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "select at least one file to apply replacements",
        ));
    }
    if targets.len() > MAX_REPLACE_FILE_LIMIT {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("cannot replace in more than {MAX_REPLACE_FILE_LIMIT} files at once"),
        ));
    }
    let repo = require_live_repo(conn, repo_id)?;
    let dir = live_repo_dir(&repo)?;

    let mut files_updated: i64 = 0;
    let mut replacements_applied: i64 = 0;
    let mut conflicts: Vec<String> = Vec::new();

    for target in targets {
        let clean = validate_repo_relative_path(&target.path)?;
        let current = files::stat_under_root(&dir, &clean)?;
        let matches_snapshot = match current {
            Some(stat) => stat.mtime == target.expected_mtime && stat.size_bytes == target.expected_size,
            None => false,
        };
        if !matches_snapshot {
            conflicts.push(clean);
            continue;
        }
        let (content, _stat) = files::read_text_file(&dir, &clean)?;
        let (updated, count, _) =
            replace_text_in_content(&content, query, replacement, whole_word, case_sensitive, 0);
        if count == 0 {
            continue;
        }
        files::write_text_file(&dir, &clean, &updated, Some(target.expected_mtime))?;
        files_updated += 1;
        replacements_applied += count as i64;
    }

    Ok(RepoReplaceApplyResult {
        repo_id: repo.id,
        files_updated,
        replacements_applied,
        conflicts,
    })
}
