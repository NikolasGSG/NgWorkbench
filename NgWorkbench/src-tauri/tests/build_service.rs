//! Build studio service tests (Stage D): repository linking against temp
//! folders, read-only Git status against a real fixture repo, VS Code
//! handoff via a recording spawner (never launches anything), and the
//! capped subprocess runner.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use ngworkbench_lib::core::build_service::{
    get_git_status, get_vscode_status, open_in_vscode_with, run_capped,
};
use ngworkbench_lib::core::build_service::{create_build_repo, delete_build_repo, list_build_repos};
use ngworkbench_lib::core::domain::{Project, Task};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{create_project, create_task};
use ngworkbench_lib::error::ErrorKind;

const KEY: [u8; 32] = [11u8; 32];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-build-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    p
}

fn scratch(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-build-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn make_repo_dir(parent: &Path, name: &str) -> PathBuf {
    let repo = parent.join(name);
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join("keep.txt"), "hello\n").unwrap();
    repo
}

fn recorder() -> (Rc<RefCell<Vec<(String, Vec<String>)>>>, impl Fn(&Path, &[String]) -> ngworkbench_lib::error::AppResult<()>) {
    let calls: Rc<RefCell<Vec<(String, Vec<String>)>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = calls.clone();
    (
        calls,
        move |program: &Path, args: &[String]| {
            sink.borrow_mut()
                .push((program.to_string_lossy().to_string(), args.to_vec()));
            Ok(())
        },
    )
}

#[test]
fn create_repo_derives_name_and_rejects_duplicates_and_non_repos() {
    let p = tmp("link");
    let base = scratch("link");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let repo_dir = make_repo_dir(&base, "my-repo");

    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "  ").unwrap();
    assert_eq!(repo.name, "my-repo");
    assert_eq!(
        repo.path,
        repo_dir.canonicalize().unwrap().to_string_lossy().to_string()
    );
    assert_eq!(list_build_repos(&conn, &proj.id).unwrap().len(), 1);

    // Same canonical path again (trailing slash form) is a Conflict.
    let with_slash = format!("{}/", repo_dir.display());
    let err = create_build_repo(&conn, &proj.id, &with_slash, "Again").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);

    // Relative path, missing folder, and a folder without .git.
    let err = create_build_repo(&conn, &proj.id, "relative/repo", "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = create_build_repo(&conn, &proj.id, "/definitely/not/here-ngw", "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let err = create_build_repo(&conn, &proj.id, plain.to_str().unwrap(), "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    // Unknown project writes nothing.
    let err = create_build_repo(&conn, "no-such-project", repo_dir.to_str().unwrap(), "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert_eq!(list_build_repos(&conn, &proj.id).unwrap().len(), 1);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn delete_repo_soft_deletes_the_link_and_keeps_the_files() {
    let p = tmp("unlink");
    let base = scratch("unlink");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let repo_dir = make_repo_dir(&base, "repo");
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();

    delete_build_repo(&conn, &repo.id).unwrap();
    assert!(list_build_repos(&conn, &proj.id).unwrap().is_empty());
    assert!(repo_dir.join("keep.txt").exists(), "repo files are never touched");
    assert!(repo_dir.join(".git").is_dir());

    let err = delete_build_repo(&conn, &repo.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    // Re-linking after delete works (the guard only sees live rows).
    let again = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    assert_ne!(again.id, repo.id);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

fn git(dir: &Path, args: &[&str]) -> bool {
    std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[test]
fn git_status_reads_a_real_fixture_repository() {
    let p = tmp("status");
    let base = scratch("status");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();

    let repo_dir = base.join("real");
    std::fs::create_dir_all(&repo_dir).unwrap();
    if !git(&repo_dir, &["init", "-q"]) {
        // No git on PATH: the service must say so honestly, never fake data.
        let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap_err();
        assert_eq!(repo.kind, ErrorKind::Validation); // no .git was created
        drop(conn);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir_all(&base);
        return;
    }
    assert!(git(&repo_dir, &["config", "user.email", "test@example.com"]));
    assert!(git(&repo_dir, &["config", "user.name", "Test User"]));
    std::fs::write(repo_dir.join("a.txt"), "one\n").unwrap();
    assert!(git(&repo_dir, &["add", "a.txt"]));
    assert!(git(&repo_dir, &["commit", "-q", "-m", "initial commit"]));
    // One unstaged modification + one untracked file.
    std::fs::write(repo_dir.join("a.txt"), "one\ntwo\n").unwrap();
    std::fs::write(repo_dir.join("new.txt"), "new\n").unwrap();

    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    let status = get_git_status(&conn, &repo.id).unwrap();

    let branch = std::process::Command::new("git")
        .args(["branch", "--show-current"])
        .current_dir(&repo_dir)
        .output()
        .unwrap();
    let expected_branch = String::from_utf8_lossy(&branch.stdout).trim().to_string();
    assert_eq!(status.branch.as_deref(), Some(expected_branch.as_str()));
    assert!(!status.detached);
    assert_eq!(status.files.len(), 2, "one modified + one untracked");
    let untracked = status.files.iter().find(|f| f.path == "new.txt").unwrap();
    assert_eq!(untracked.category.as_str(), "untracked");
    let modified = status.files.iter().find(|f| f.path == "a.txt").unwrap();
    assert_eq!(modified.category.as_str(), "unstaged");
    assert_eq!(status.commits.len(), 1);
    assert_eq!(status.commits[0].subject, "initial commit");
    assert_eq!(status.commits[0].author, "Test User");
    assert!(status.head_short.is_some());

    // Unknown repo id is NotFound.
    let err = get_git_status(&conn, "no-such-repo").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn vscode_status_shape_is_honest_on_this_machine() {
    let status = get_vscode_status();
    if status.installed {
        assert!(status.code_path.as_deref().is_some_and(|p| p.ends_with("code")));
    } else {
        assert_eq!(status.code_path, None);
    }
}

#[test]
fn open_in_vscode_records_argv_and_refuses_bad_targets() {
    let p = tmp("vscode");
    let base = scratch("vscode");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("Proj", "/tmp/p").unwrap();
    let other = Project::new("Other", "/tmp/o").unwrap();
    create_project(&conn, &proj).unwrap();
    create_project(&conn, &other).unwrap();
    let task = Task::new(&proj.id, "Fix the thing").unwrap();
    create_task(&conn, &task).unwrap();
    let foreign = Task::new(&other.id, "Elsewhere").unwrap();
    create_task(&conn, &foreign).unwrap();

    let repo_dir = make_repo_dir(&base, "repo");
    std::fs::create_dir_all(repo_dir.join("src")).unwrap();
    std::fs::write(repo_dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    let canonical = repo_dir.canonicalize().unwrap();
    let fake_code = PathBuf::from("/fake/code");

    // Folder open.
    let (calls, spawn) = recorder();
    let result = open_in_vscode_with(
        &conn,
        &repo.id,
        None,
        None,
        Some(&task.id),
        Some(fake_code.clone()),
        &spawn,
    )
    .unwrap();
    assert_eq!(result.project_name, "Proj");
    assert_eq!(result.task_title.as_deref(), Some("Fix the thing"));
    assert_eq!(
        calls.borrow()[0].1,
        vec!["-r".to_string(), canonical.to_string_lossy().to_string()]
    );

    // File + line open.
    let (calls, spawn) = recorder();
    open_in_vscode_with(
        &conn,
        &repo.id,
        Some("src/main.rs"),
        Some(7),
        None,
        Some(fake_code.clone()),
        &spawn,
    )
    .unwrap();
    let expected_file = canonical.join("src/main.rs").to_string_lossy().to_string();
    assert_eq!(
        calls.borrow()[0].1,
        vec!["-r".to_string(), "--goto".to_string(), format!("{expected_file}:7")]
    );

    // Not installed: IntegrationUnavailable and nothing spawned.
    let (calls, spawn) = recorder();
    let err = open_in_vscode_with(&conn, &repo.id, None, None, None, None, &spawn).unwrap_err();
    assert_eq!(err.kind, ErrorKind::IntegrationUnavailable);
    assert!(calls.borrow().is_empty());

    // Escaping the repo and missing files are refused before any spawn.
    let (calls, spawn) = recorder();
    let err = open_in_vscode_with(
        &conn,
        &repo.id,
        Some("../outside.rs"),
        None,
        None,
        Some(fake_code.clone()),
        &spawn,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = open_in_vscode_with(
        &conn,
        &repo.id,
        Some("nope.rs"),
        None,
        None,
        Some(fake_code.clone()),
        &spawn,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(calls.borrow().is_empty());

    // A task from another project is refused.
    let err = open_in_vscode_with(
        &conn,
        &repo.id,
        None,
        None,
        Some(&foreign.id),
        Some(fake_code),
        &spawn,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn run_capped_captures_exit_codes_and_enforces_caps() {
    let cwd = std::env::temp_dir();
    let ok = run_capped(
        "echo",
        &["hello".to_string()],
        &cwd,
        Duration::from_secs(5),
        1024,
    )
    .unwrap();
    assert_eq!(ok.exit_code, Some(0));
    assert!(ok.stdout.contains("hello"));
    assert!(!ok.timed_out);
    assert!(!ok.truncated);

    let failed = run_capped(
        "false",
        &[],
        &cwd,
        Duration::from_secs(5),
        1024,
    )
    .unwrap();
    assert_eq!(failed.exit_code, Some(1));

    let missing = run_capped(
        "ngw-definitely-not-a-program",
        &[],
        &cwd,
        Duration::from_secs(5),
        1024,
    )
    .unwrap_err();
    assert_eq!(missing.kind, ErrorKind::IntegrationUnavailable);

    let slow = run_capped(
        "sleep",
        &["5".to_string()],
        &cwd,
        Duration::from_millis(150),
        1024,
    )
    .unwrap();
    assert!(slow.timed_out);
    assert_eq!(slow.exit_code, None);

    let big = run_capped(
        "echo",
        &["x".repeat(500)],
        &cwd,
        Duration::from_secs(5),
        100,
    )
    .unwrap();
    assert!(big.truncated);
    assert_eq!(big.stdout.len(), 100);
}

// ---------- Dev commands ----------

use ngworkbench_lib::core::build_service::{
    create_dev_command, delete_dev_command, list_dev_command_runs, list_dev_commands,
    run_dev_command,
};

fn dev_fixture(name: &str) -> (PathBuf, PathBuf, ngworkbench_lib::core::domain::Project, ngworkbench_lib::core::build::BuildRepo, rusqlite::Connection) {
    let p = tmp(name);
    let base = scratch(name);
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let repo_dir = make_repo_dir(&base, "repo");
    std::fs::create_dir_all(repo_dir.join("sub")).unwrap();
    std::fs::write(repo_dir.join("sub/only-here.txt"), "x\n").unwrap();
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    (p, base, proj, repo, conn)
}

#[test]
fn create_dev_command_validates_scope_parse_and_timeout() {
    let (p, base, proj, repo, conn) = dev_fixture("dev-create");
    let other = Project::new("Other", "/tmp/o").unwrap();
    create_project(&conn, &other).unwrap();
    let other_repo_dir = make_repo_dir(&base, "other-repo");
    let other_repo = create_build_repo(&conn, &other.id, other_repo_dir.to_str().unwrap(), "").unwrap();

    // Default timeout is applied when omitted.
    let stored = create_dev_command(&conn, &proj.id, &repo.id, "Tests", "cargo test", "", None).unwrap();
    assert_eq!(stored.timeout_seconds, 120);

    // Shell operators are refused at save and nothing is written.
    let err = create_dev_command(&conn, &proj.id, &repo.id, "Bad", "cargo test && echo hi", "", None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    // Timeout out of range.
    let err = create_dev_command(&conn, &proj.id, &repo.id, "Bad", "echo hi", "", Some(0)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    // A repo from another project is refused.
    let err = create_dev_command(&conn, &proj.id, &other_repo.id, "Bad", "echo hi", "", None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    // Working dir escaping the repo is refused.
    let err = create_dev_command(&conn, &proj.id, &repo.id, "Bad", "echo hi", "../outside", None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    assert_eq!(list_dev_commands(&conn, &proj.id).unwrap().len(), 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn run_dev_command_executes_argv_records_history_and_reports_exit() {
    let (p, base, proj, repo, conn) = dev_fixture("dev-run");
    let echo_cmd = create_dev_command(&conn, &proj.id, &repo.id, "Echo", "echo hello-dev", "", None).unwrap();
    let result = run_dev_command(&conn, &echo_cmd.id).unwrap();
    assert_eq!(result.exit_code, Some(0));
    assert!(!result.timed_out);
    assert!(result.output.contains("hello-dev"));
    assert!(result.duration_ms >= 0);

    let runs = list_dev_command_runs(&conn, &echo_cmd.id, None).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].id, result.run_id);
    assert_eq!(runs[0].exit_code, Some(0));

    // Exit code 1 is reported, not hidden.
    let false_cmd = create_dev_command(&conn, &proj.id, &repo.id, "False", "false", "", None).unwrap();
    let result = run_dev_command(&conn, &false_cmd.id).unwrap();
    assert_eq!(result.exit_code, Some(1));

    // A missing program records the attempt with an honest message.
    let missing_cmd = create_dev_command(&conn, &proj.id, &repo.id, "Missing", "ngw-no-such-program-xyz", "", None).unwrap();
    let result = run_dev_command(&conn, &missing_cmd.id).unwrap();
    assert_eq!(result.exit_code, None);
    assert!(result.output.contains("was not found"), "output: {}", result.output);
    assert_eq!(list_dev_command_runs(&conn, &missing_cmd.id, None).unwrap().len(), 1);

    // Unknown command is NotFound and records nothing.
    assert_eq!(run_dev_command(&conn, "no-such-command").unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(list_dev_command_runs(&conn, "no-such-command", None).unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn run_dev_command_respects_working_dir_and_timeout() {
    let (p, base, proj, repo, conn) = dev_fixture("dev-cwd");
    // `ls` inside sub/ sees only-here.txt; the repo root does not.
    let ls_cmd = create_dev_command(&conn, &proj.id, &repo.id, "List sub", "ls", "sub", Some(10)).unwrap();
    let result = run_dev_command(&conn, &ls_cmd.id).unwrap();
    assert_eq!(result.exit_code, Some(0));
    assert!(result.output.contains("only-here.txt"), "output: {}", result.output);

    // A missing working dir is refused before spawn, with no run recorded.
    let bad_cmd = create_dev_command(&conn, &proj.id, &repo.id, "Bad cwd", "echo hi", "no-such-dir", None).unwrap();
    assert_eq!(run_dev_command(&conn, &bad_cmd.id).unwrap_err().kind, ErrorKind::NotFound);
    assert!(list_dev_command_runs(&conn, &bad_cmd.id, None).unwrap().is_empty());

    // Timeout kills the run and records timed_out (1 s minimum stored timeout).
    let sleep_cmd = create_dev_command(&conn, &proj.id, &repo.id, "Sleep", "sleep 5", "", Some(1)).unwrap();
    let result = run_dev_command(&conn, &sleep_cmd.id).unwrap();
    assert!(result.timed_out);
    assert_eq!(result.exit_code, None);
    assert!(result.duration_ms >= 900, "duration: {}", result.duration_ms);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn delete_dev_command_soft_deletes_and_blocks_runs() {
    let (p, base, proj, repo, conn) = dev_fixture("dev-delete");
    let cmd = create_dev_command(&conn, &proj.id, &repo.id, "Echo", "echo hi", "", None).unwrap();
    delete_dev_command(&conn, &cmd.id).unwrap();
    assert!(list_dev_commands(&conn, &proj.id).unwrap().is_empty());
    assert_eq!(run_dev_command(&conn, &cmd.id).unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(delete_dev_command(&conn, &cmd.id).unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Commit-to-task links ----------

use ngworkbench_lib::core::build::{short_id, MatchRule};
use ngworkbench_lib::core::build_service::{
    link_commit_to_task, list_commit_links, suggest_commit_links, unlink_commit,
};

/// A real git repo with the given commit subjects (one commit each).
fn git_repo_with_commits(parent: &Path, name: &str, subjects: &[String]) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(git(&dir, &["init", "-q"]), "git init");
    assert!(git(&dir, &["config", "user.email", "test@example.com"]));
    assert!(git(&dir, &["config", "user.name", "Test User"]));
    for (i, subject) in subjects.iter().enumerate() {
        std::fs::write(dir.join(format!("file{i}.txt")), format!("{i}\n")).unwrap();
        assert!(git(&dir, &["add", "."]));
        assert!(git(&dir, &["commit", "-q", "-m", subject]), "commit {subject}");
    }
    dir
}

#[test]
fn commit_links_manual_duplicate_scope_and_unlink() {
    let p = tmp("links");
    let base = scratch("links");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    let other = Project::new("Other", "/tmp/o").unwrap();
    create_project(&conn, &proj).unwrap();
    create_project(&conn, &other).unwrap();
    let task = Task::new(&proj.id, "Fix login").unwrap();
    create_task(&conn, &task).unwrap();
    let foreign = Task::new(&other.id, "Elsewhere").unwrap();
    create_task(&conn, &foreign).unwrap();
    let repo_dir = make_repo_dir(&base, "repo");
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    let hash = "ABCDEF1234567890abcdef1234567890abcdef12";

    let link = link_commit_to_task(&conn, &repo.id, hash, &task.id, "  fix login  ", MatchRule::Manual).unwrap();
    assert_eq!(link.commit_hash, "abcdef1234567890abcdef1234567890abcdef12");
    assert_eq!(link.subject, "fix login");
    assert_eq!(link.task_title.as_deref(), Some("Fix login"));
    assert_eq!(list_commit_links(&conn, &repo.id).unwrap().len(), 1);

    // Duplicate live pair is a Conflict; bad hash and foreign task refused.
    let err = link_commit_to_task(&conn, &repo.id, hash, &task.id, "", MatchRule::Manual).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    let err = link_commit_to_task(&conn, &repo.id, "not-hex!", &task.id, "", MatchRule::Manual).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = link_commit_to_task(&conn, &repo.id, hash, &foreign.id, "", MatchRule::Manual).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = link_commit_to_task(&conn, "no-repo", hash, &task.id, "", MatchRule::Manual).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert_eq!(list_commit_links(&conn, &repo.id).unwrap().len(), 1);

    // Unlink soft-deletes; a second unlink is NotFound; relinking works.
    unlink_commit(&conn, &link.id).unwrap();
    assert!(list_commit_links(&conn, &repo.id).unwrap().is_empty());
    assert_eq!(unlink_commit(&conn, &link.id).unwrap_err().kind, ErrorKind::NotFound);
    let relinked = link_commit_to_task(&conn, &repo.id, hash, &task.id, "fix login", MatchRule::Manual).unwrap();
    assert_ne!(relinked.id, link.id);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn suggest_commit_links_applies_the_chosen_rule_and_skips_linked_pairs() {
    let p = tmp("suggest");
    let base = scratch("suggest");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let tagged = Task::new(&proj.id, "Unrelated title").unwrap();
    create_task(&conn, &tagged).unwrap();
    let titled = Task::new(&proj.id, "Polish the onboarding flow").unwrap();
    create_task(&conn, &titled).unwrap();

    let subjects = vec![
        format!("work on the parser #{}", short_id(&tagged.id)),
        "Polish the onboarding flow for new users".to_string(),
        "tidy".to_string(),
    ];
    let repo_dir = git_repo_with_commits(&base, "real", &subjects);
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();

    // Manual rule suggests nothing.
    assert!(suggest_commit_links(&conn, &repo.id, MatchRule::Manual).unwrap().is_empty());

    // Task-id rule finds the tagged commit only.
    let by_id = suggest_commit_links(&conn, &repo.id, MatchRule::TaskIdInSubject).unwrap();
    assert_eq!(by_id.len(), 1);
    assert_eq!(by_id[0].task_id, tagged.id);
    assert_eq!(by_id[0].matched_by, MatchRule::TaskIdInSubject);
    assert!(by_id[0].subject.contains('#'));

    // Title rule finds the titled commit only.
    let by_title = suggest_commit_links(&conn, &repo.id, MatchRule::TitleInSubject).unwrap();
    assert_eq!(by_title.len(), 1);
    assert_eq!(by_title[0].task_id, titled.id);

    // After linking, the pair is no longer suggested.
    link_commit_to_task(
        &conn,
        &repo.id,
        &by_id[0].commit_hash,
        &by_id[0].task_id,
        &by_id[0].subject,
        MatchRule::TaskIdInSubject,
    )
    .unwrap();
    assert!(suggest_commit_links(&conn, &repo.id, MatchRule::TaskIdInSubject).unwrap().is_empty());

    // Unknown repo is NotFound for suggest/list too.
    assert_eq!(
        suggest_commit_links(&conn, "no-repo", MatchRule::TitleInSubject).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(list_commit_links(&conn, "no-repo").unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Issue tracker ----------

use ngworkbench_lib::core::build::{IssueStatus, Severity};
use ngworkbench_lib::core::build_service::{
    create_build_issue, delete_build_issue, list_build_issues, set_build_issue_status,
};

#[test]
fn issues_crud_scope_status_and_delete() {
    let p = tmp("issues");
    let base = scratch("issues");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    let other = Project::new("Other", "/tmp/o").unwrap();
    create_project(&conn, &proj).unwrap();
    create_project(&conn, &other).unwrap();
    let task = Task::new(&proj.id, "Login task").unwrap();
    create_task(&conn, &task).unwrap();
    let foreign_task = Task::new(&other.id, "Elsewhere").unwrap();
    create_task(&conn, &foreign_task).unwrap();
    let repo_dir = make_repo_dir(&base, "repo");
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    let other_repo_dir = make_repo_dir(&base, "other-repo");
    let other_repo = create_build_repo(&conn, &other.id, other_repo_dir.to_str().unwrap(), "").unwrap();

    let issue = create_build_issue(
        &conn,
        &proj.id,
        Some(&repo.id),
        Some(&task.id),
        "  Login fails on Safari  ",
        "1. Open login\n2. Submit\nActual: spinner\nExpected: error",
        Severity::High,
        "macOS 13.7.8, Safari 16.6",
    )
    .unwrap();
    assert_eq!(issue.title, "Login fails on Safari");
    assert_eq!(issue.status, IssueStatus::Open);
    assert_eq!(issue.severity, Severity::High);
    assert_eq!(issue.task_title.as_deref(), Some("Login task"));

    // Refusals write nothing.
    let err = create_build_issue(&conn, &proj.id, Some(&other_repo.id), None, "X", "", Severity::Low, "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = create_build_issue(&conn, &proj.id, None, Some(&foreign_task.id), "X", "", Severity::Low, "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = create_build_issue(&conn, &proj.id, Some("no-repo"), None, "X", "", Severity::Low, "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = create_build_issue(&conn, &proj.id, None, Some("no-task"), "X", "", Severity::Low, "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = create_build_issue(&conn, "no-project", None, None, "X", "", Severity::Low, "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = create_build_issue(&conn, &proj.id, None, None, "  ", "", Severity::Low, "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(list_build_issues(&conn, &proj.id, None).unwrap().len(), 1);

    // Status filter + transitions.
    let second = create_build_issue(&conn, &proj.id, None, None, "Typo in docs", "", Severity::Low, "").unwrap();
    assert_eq!(list_build_issues(&conn, &proj.id, Some(IssueStatus::Open)).unwrap().len(), 2);
    let moved = set_build_issue_status(&conn, &issue.id, IssueStatus::InProgress).unwrap();
    assert_eq!(moved.status, IssueStatus::InProgress);
    assert!(moved.revision > issue.revision);
    assert_eq!(list_build_issues(&conn, &proj.id, Some(IssueStatus::Open)).unwrap().len(), 1);
    assert_eq!(list_build_issues(&conn, &proj.id, Some(IssueStatus::InProgress)).unwrap()[0].id, issue.id);
    assert_eq!(set_build_issue_status(&conn, "no-issue", IssueStatus::Closed).unwrap_err().kind, ErrorKind::NotFound);

    // Delete soft-deletes; further status/delete are NotFound.
    delete_build_issue(&conn, &second.id).unwrap();
    assert_eq!(list_build_issues(&conn, &proj.id, None).unwrap().len(), 1);
    assert_eq!(delete_build_issue(&conn, &second.id).unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(set_build_issue_status(&conn, &second.id, IssueStatus::Closed).unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Release tracker ----------

use ngworkbench_lib::core::build::{ReleaseCheck, ReleaseStatus};
use ngworkbench_lib::core::build_service::{
    create_build_release, delete_build_release, list_build_releases, update_build_release,
};

#[test]
fn releases_create_checks_status_stamp_and_delete() {
    let p = tmp("releases");
    let base = scratch("releases");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    let other = Project::new("Other", "/tmp/o").unwrap();
    create_project(&conn, &proj).unwrap();
    create_project(&conn, &other).unwrap();
    let repo_dir = make_repo_dir(&base, "repo");
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    let other_repo_dir = make_repo_dir(&base, "other-repo");
    let other_repo = create_build_repo(&conn, &other.id, other_repo_dir.to_str().unwrap(), "").unwrap();

    let release = create_build_release(
        &conn,
        &proj.id,
        Some(&repo.id),
        "1.2.0",
        "changes text",
        "known issue text",
    )
    .unwrap();
    assert_eq!(release.status, ReleaseStatus::Planned);
    assert_eq!(release.released_at, None);
    assert!(release.checks.is_empty());

    // Scope/validation refusals write nothing.
    assert_eq!(
        create_build_release(&conn, &proj.id, Some(&other_repo.id), "9", "", "").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        create_build_release(&conn, "no-project", None, "9", "", "").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        create_build_release(&conn, &proj.id, None, "  ", "", "").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(list_build_releases(&conn, &proj.id).unwrap().len(), 1);

    // Checks persist; labels are trimmed.
    let checks = vec![
        ReleaseCheck { label: "  Tests pass ".to_string(), done: true },
        ReleaseCheck { label: "Notes updated".to_string(), done: false },
    ];
    let updated = update_build_release(&conn, &release.id, ReleaseStatus::Planned, &checks).unwrap();
    assert_eq!(updated.checks.len(), 2);
    assert_eq!(updated.checks[0].label, "Tests pass");
    assert!(updated.checks[0].done);
    assert_eq!(updated.released_at, None);

    // Invalid checks are refused and the stored ones stay.
    let blank = vec![ReleaseCheck { label: " ".to_string(), done: false }];
    assert_eq!(
        update_build_release(&conn, &release.id, ReleaseStatus::Planned, &blank).unwrap_err().kind,
        ErrorKind::Validation
    );
    let too_many: Vec<ReleaseCheck> = (0..51)
        .map(|i| ReleaseCheck { label: format!("check {i}"), done: false })
        .collect();
    assert_eq!(
        update_build_release(&conn, &release.id, ReleaseStatus::Planned, &too_many).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(list_build_releases(&conn, &proj.id).unwrap()[0].checks.len(), 2);

    // Released stamps released_at once; Archived keeps it; Planned clears it.
    let before = ngworkbench_lib::core::domain::now_ms();
    let released = update_build_release(&conn, &release.id, ReleaseStatus::Released, &checks).unwrap();
    let stamp = released.released_at.expect("released_at stamped");
    assert!(stamp >= before - 1000 && stamp <= ngworkbench_lib::core::domain::now_ms() + 1000);
    let archived = update_build_release(&conn, &release.id, ReleaseStatus::Archived, &checks).unwrap();
    assert_eq!(archived.released_at, Some(stamp));
    let replanned = update_build_release(&conn, &release.id, ReleaseStatus::Planned, &checks).unwrap();
    assert_eq!(replanned.released_at, None);

    // Delete soft-deletes; update/delete afterwards are NotFound.
    delete_build_release(&conn, &release.id).unwrap();
    assert!(list_build_releases(&conn, &proj.id).unwrap().is_empty());
    assert_eq!(
        update_build_release(&conn, &release.id, ReleaseStatus::Released, &checks).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(delete_build_release(&conn, &release.id).unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Snippets + environment notes ----------

use ngworkbench_lib::core::build_service::{
    create_build_snippet, create_env_note, delete_build_snippet, delete_env_note,
    list_build_snippets, list_env_notes,
};

#[test]
fn snippets_and_env_notes_crud_scope_and_delete() {
    let p = tmp("snippets");
    let base = scratch("snippets");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    let other = Project::new("Other", "/tmp/o").unwrap();
    create_project(&conn, &proj).unwrap();
    create_project(&conn, &other).unwrap();
    let repo_dir = make_repo_dir(&base, "repo");
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    let other_repo_dir = make_repo_dir(&base, "other-repo");
    let other_repo = create_build_repo(&conn, &other.id, other_repo_dir.to_str().unwrap(), "").unwrap();

    let snippet = create_build_snippet(
        &conn,
        &proj.id,
        Some(&repo.id),
        "Retry helper",
        "rust",
        "fn retry() {}\n",
        "src/retry.rs:10",
    )
    .unwrap();
    assert_eq!(snippet.language, "rust");
    assert_eq!(snippet.code, "fn retry() {}");
    assert_eq!(snippet.source_ref, "src/retry.rs:10");

    // Refusals: foreign repo, blank code, blank title — nothing written.
    assert_eq!(
        create_build_snippet(&conn, &proj.id, Some(&other_repo.id), "X", "", "code", "").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        create_build_snippet(&conn, &proj.id, None, "X", "", "   ", "").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        create_build_snippet(&conn, &proj.id, None, " ", "", "code", "").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        create_build_snippet(&conn, "no-project", None, "X", "", "code", "").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(list_build_snippets(&conn, &proj.id).unwrap().len(), 1);

    let note = create_env_note(
        &conn,
        &proj.id,
        Some(&repo.id),
        "Local setup",
        "cp .env.example .env\nRun the dev server on port 5173.",
    )
    .unwrap();
    assert_eq!(note.title, "Local setup");
    assert_eq!(
        create_env_note(&conn, &proj.id, Some(&other_repo.id), "X", "").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(list_env_notes(&conn, &proj.id).unwrap().len(), 1);

    // Deletes soft-delete; second delete is NotFound.
    delete_build_snippet(&conn, &snippet.id).unwrap();
    assert!(list_build_snippets(&conn, &proj.id).unwrap().is_empty());
    assert_eq!(delete_build_snippet(&conn, &snippet.id).unwrap_err().kind, ErrorKind::NotFound);
    delete_env_note(&conn, &note.id).unwrap();
    assert!(list_env_notes(&conn, &proj.id).unwrap().is_empty());
    assert_eq!(delete_env_note(&conn, &note.id).unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(delete_env_note(&conn, "no-note").unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Repo files (BN-1) ----------

use ngworkbench_lib::core::build_service::{
    get_repo_file_info, list_repo_files, read_repo_file, save_repo_file,
};

fn repo_file_fixture(name: &str) -> (PathBuf, PathBuf, Project, ngworkbench_lib::core::build::BuildRepo, rusqlite::Connection, PathBuf) {
    let p = tmp(name);
    let base = scratch(name);
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let repo_dir = make_repo_dir(&base, "repo");
    std::fs::create_dir_all(repo_dir.join("src")).unwrap();
    std::fs::write(repo_dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(repo_dir.join("README.md"), "# Hi\n").unwrap();
    std::fs::create_dir_all(repo_dir.join("node_modules/pkg")).unwrap();
    std::fs::write(repo_dir.join("node_modules/pkg/index.js"), "x\n").unwrap();
    std::fs::create_dir_all(repo_dir.join("target/debug")).unwrap();
    std::fs::write(repo_dir.join("target/debug/app.bin"), "bin\n").unwrap();
    std::fs::write(repo_dir.join("build.rs"), "fn main() {}\n").unwrap();
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();
    (p, base, proj, repo, conn, repo_dir)
}

#[test]
fn list_repo_files_skips_heavy_dirs_and_dotfiles() {
    let (p, base, _proj, repo, conn, _repo_dir) = repo_file_fixture("files-list");
    let list = list_repo_files(&conn, &repo.id).unwrap();
    let paths: Vec<&str> = list.files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"src/main.rs"), "{paths:?}");
    assert!(paths.contains(&"README.md"));
    assert!(paths.contains(&"build.rs"), "files named build.rs stay");
    assert!(paths.contains(&"keep.txt"));
    assert!(!paths.iter().any(|x| x.contains("node_modules")), "{paths:?}");
    assert!(!paths.iter().any(|x| x.contains("target/")), "{paths:?}");
    assert!(!list.truncated);
    // Sorted (filesystem scan order).
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted);

    assert_eq!(list_repo_files(&conn, "no-repo").unwrap_err().kind, ErrorKind::NotFound);
    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn read_and_info_repo_files_guard_paths_and_missing() {
    let (p, base, _proj, repo, conn, repo_dir) = repo_file_fixture("files-read");
    let content = read_repo_file(&conn, &repo.id, "src/main.rs").unwrap();
    assert_eq!(content.content, "fn main() {}\n");
    assert_eq!(content.name, "main.rs");
    assert!(content.size_bytes > 0 && content.mtime > 0);

    let info = get_repo_file_info(&conn, &repo.id, "src/main.rs").unwrap();
    assert!(info.exists);
    assert_eq!(info.size_bytes, Some(content.size_bytes));
    let missing = get_repo_file_info(&conn, &repo.id, "src/nope.rs").unwrap();
    assert!(!missing.exists);
    assert_eq!(missing.size_bytes, None);

    // Traversal and missing reads are refused; binary content is refused.
    assert_eq!(read_repo_file(&conn, &repo.id, "../outside.rs").unwrap_err().kind, ErrorKind::Validation);
    assert_eq!(read_repo_file(&conn, &repo.id, "src/nope.rs").unwrap_err().kind, ErrorKind::NotFound);
    std::fs::write(repo_dir.join("bin.dat"), [0xff, 0xfe, 0x00, 0x01]).unwrap();
    assert_eq!(read_repo_file(&conn, &repo.id, "bin.dat").unwrap_err().kind, ErrorKind::Validation);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn save_repo_file_checks_mtime_and_size_and_creates_only_when_unexpected() {
    let (p, base, _proj, repo, conn, repo_dir) = repo_file_fixture("files-save");
    let before = read_repo_file(&conn, &repo.id, "src/main.rs").unwrap();

    // Happy path with matching mtime+size.
    let saved = save_repo_file(
        &conn,
        &repo.id,
        "src/main.rs",
        "fn main() { println!(\"hi\"); }\n",
        Some(before.mtime),
        Some(before.size_bytes),
    )
    .unwrap();
    assert_eq!(saved.content, "fn main() { println!(\"hi\"); }\n");
    assert_eq!(
        std::fs::read_to_string(repo_dir.join("src/main.rs")).unwrap(),
        saved.content
    );

    // Stale size guard: Conflict, disk untouched.
    let err = save_repo_file(
        &conn,
        &repo.id,
        "src/main.rs",
        "sneaky overwrite\n",
        Some(saved.mtime),
        Some(before.size_bytes),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(
        std::fs::read_to_string(repo_dir.join("src/main.rs")).unwrap(),
        saved.content
    );

    // Stale mtime guard likewise.
    let err = save_repo_file(&conn, &repo.id, "src/main.rs", "x\n", Some(before.mtime), None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);

    // Missing file: with expectations -> Conflict (never silent recreate);
    // without expectations -> created.
    let err = save_repo_file(&conn, &repo.id, "src/new.rs", "fn x() {}\n", Some(123), None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(!repo_dir.join("src/new.rs").exists());
    let created = save_repo_file(&conn, &repo.id, "src/new.rs", "fn x() {}\n", None, None).unwrap();
    assert!(created.mtime > 0);
    assert!(repo_dir.join("src/new.rs").exists());

    // Traversal refused.
    assert_eq!(
        save_repo_file(&conn, &repo.id, "../escape.rs", "x\n", None, None).unwrap_err().kind,
        ErrorKind::Validation
    );

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Build editor settings (BN-3) ----------

use ngworkbench_lib::core::build_service::{
    get_build_editor_settings, set_build_editor_settings, BuildEditorSettings,
    BUILD_EDITOR_SETTINGS_KEY,
};
use ngworkbench_lib::core::repositories;

#[test]
fn editor_settings_default_round_trip_and_sanitize() {
    let p = tmp("editor-settings");
    let conn = open_cache(&p, &KEY).unwrap();

    let defaults = get_build_editor_settings(&conn).unwrap();
    assert_eq!(defaults, BuildEditorSettings::default());
    assert_eq!(defaults.font_size, 13);

    let custom = BuildEditorSettings {
        word_wrap: true,
        font_size: 16,
        tab_size: 4,
        auto_close: false,
        format_on_save_command_id: None,
    };
    let saved = set_build_editor_settings(&conn, &custom).unwrap();
    assert_eq!(saved, custom);
    assert_eq!(get_build_editor_settings(&conn).unwrap(), custom);

    // Out-of-range values are refused on write.
    let bad_font = BuildEditorSettings { font_size: 99, ..custom.clone() };
    assert_eq!(set_build_editor_settings(&conn, &bad_font).unwrap_err().kind, ErrorKind::Validation);
    let bad_tab = BuildEditorSettings { tab_size: 3, ..custom.clone() };
    assert_eq!(set_build_editor_settings(&conn, &bad_tab).unwrap_err().kind, ErrorKind::Validation);
    assert_eq!(get_build_editor_settings(&conn).unwrap(), custom);

    // Corrupt stored JSON falls back to defaults; out-of-range stored
    // values sanitize per-field.
    repositories::set_setting(&conn, BUILD_EDITOR_SETTINGS_KEY, "not json").unwrap();
    assert_eq!(get_build_editor_settings(&conn).unwrap(), BuildEditorSettings::default());
    repositories::set_setting(
        &conn,
        BUILD_EDITOR_SETTINGS_KEY,
        r#"{"word_wrap":true,"font_size":500,"tab_size":7,"auto_close":false,"format_on_save_command_id":null}"#,
    )
    .unwrap();
    let sanitized = get_build_editor_settings(&conn).unwrap();
    assert!(sanitized.word_wrap);
    assert_eq!(sanitized.font_size, 13);
    assert_eq!(sanitized.tab_size, 2);
    assert!(!sanitized.auto_close);

    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn editor_settings_format_command_must_exist() {
    let (p, base, proj, repo, conn) = dev_fixture("editor-settings-fmt");
    let cmd = create_dev_command(&conn, &proj.id, &repo.id, "Fmt", "echo formatted", "", None).unwrap();
    let settings = BuildEditorSettings {
        format_on_save_command_id: Some(cmd.id.clone()),
        ..BuildEditorSettings::default()
    };
    assert!(set_build_editor_settings(&conn, &settings).is_ok());

    let unknown = BuildEditorSettings {
        format_on_save_command_id: Some("no-such-command".to_string()),
        ..BuildEditorSettings::default()
    };
    assert_eq!(set_build_editor_settings(&conn, &unknown).unwrap_err().kind, ErrorKind::NotFound);

    // Deleted formatter commands are refused too.
    delete_dev_command(&conn, &cmd.id).unwrap();
    assert_eq!(set_build_editor_settings(&conn, &settings).unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Repo diff (BN-5) ----------

use ngworkbench_lib::core::build_service::get_repo_diff;

#[test]
fn repo_diff_reads_unstaged_and_staged_changes() {
    let p = tmp("diff");
    let base = scratch("diff");
    let repo_dir = git_repo_with_commits(&base, "real", &["initial".to_string()]);
    let file = repo_dir.join("file0.txt");
    std::fs::write(&file, "changed line\n").unwrap();

    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();

    // Unstaged (working tree) diff for the one file.
    let unstaged = get_repo_diff(&conn, &repo.id, Some("file0.txt"), false).unwrap();
    assert!(!unstaged.staged);
    assert_eq!(unstaged.files.len(), 1);
    assert_eq!(unstaged.files[0].new_path, "file0.txt");
    assert_eq!(unstaged.files[0].change_kind, "modified");
    let texts: Vec<String> = unstaged.files[0].hunks[0]
        .lines
        .iter()
        .map(|l| format!("{:?}:{}", l.kind, l.text))
        .collect();
    assert!(texts.iter().any(|t| t.contains("changed line")), "{texts:?}");

    // Nothing staged yet.
    let staged_empty = get_repo_diff(&conn, &repo.id, Some("file0.txt"), true).unwrap();
    assert!(staged_empty.files.is_empty());

    // After staging, the staged diff carries it and unstaged is clean.
    assert!(git(&repo_dir, &["add", "file0.txt"]));
    let staged = get_repo_diff(&conn, &repo.id, None, true).unwrap();
    assert!(staged.staged);
    assert_eq!(staged.files.len(), 1);
    let unstaged_clean = get_repo_diff(&conn, &repo.id, None, false).unwrap();
    assert!(unstaged_clean.files.is_empty());

    // Traversal refused; unknown repo NotFound.
    assert_eq!(
        get_repo_diff(&conn, &repo.id, Some("../escape"), false).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        get_repo_diff(&conn, "no-repo", None, false).unwrap_err().kind,
        ErrorKind::NotFound
    );

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Git blame + repo text search (BN-7) ----------

use ngworkbench_lib::core::build_service::{get_repo_file_blame, search_repo_files};

#[test]
fn repo_file_blame_reads_commits_and_respects_cap_and_guards() {
    let p = tmp("blame");
    let base = scratch("blame");
    let repo_dir = git_repo_with_commits(&base, "real", &["first commit".to_string()]);
    let file = repo_dir.join("notes.txt");
    std::fs::write(&file, "alpha\nbeta\ngamma\n").unwrap();
    assert!(git(&repo_dir, &["add", "notes.txt"]));
    assert!(git(&repo_dir, &["commit", "-m", "add notes"]));

    // Edit only line 2 in a second commit so porcelain has both commits + repeated lines.
    std::fs::write(&file, "alpha\nbeta edited\ngamma\n").unwrap();
    assert!(git(&repo_dir, &["add", "notes.txt"]));
    assert!(git(&repo_dir, &["commit", "-m", "edit beta"]));

    // Also add an untracked file to test refusal.
    std::fs::write(repo_dir.join("untracked.txt"), "hi\n").unwrap();

    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();

    let blame = get_repo_file_blame(&conn, &repo.id, "notes.txt", None).unwrap();
    assert!(!blame.truncated);
    assert_eq!(blame.lines.len(), 3);
    assert_eq!(blame.lines[0].line, 1);
    assert_eq!(blame.lines[0].summary, "add notes");
    assert!(!blame.lines[0].author.is_empty());
    assert_eq!(blame.lines[1].line, 2);
    assert_eq!(blame.lines[1].summary, "edit beta");
    assert_eq!(blame.lines[2].line, 3);
    assert_eq!(blame.lines[2].summary, "add notes");
    assert_eq!(blame.lines[2].author, blame.lines[0].author);

    // Line cap truncates cleanly with -L 1,2.
    let capped = get_repo_file_blame(&conn, &repo.id, "notes.txt", Some(2)).unwrap();
    assert!(capped.truncated);
    assert_eq!(capped.lines.len(), 2);

    // Guards: traversal, missing file, untracked file, unknown repo.
    assert_eq!(
        get_repo_file_blame(&conn, &repo.id, "../escape", None).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        get_repo_file_blame(&conn, &repo.id, "missing.txt", None).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        get_repo_file_blame(&conn, &repo.id, "untracked.txt", None).unwrap_err().kind,
        ErrorKind::Io
    );
    assert_eq!(
        get_repo_file_blame(&conn, "no-repo", "notes.txt", None).unwrap_err().kind,
        ErrorKind::NotFound
    );

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn search_repo_files_finds_references_and_skips_heavy_and_binary() {
    let p = tmp("search");
    let base = scratch("search");
    let repo_dir = base.join("repo");
    std::fs::create_dir_all(repo_dir.join(".git")).unwrap();
    std::fs::create_dir_all(repo_dir.join("src")).unwrap();
    std::fs::create_dir_all(repo_dir.join("node_modules/pkg")).unwrap();

    std::fs::write(
        repo_dir.join("src/a.rs"),
        "fn render() {}\nfn render_all() {}\nfn call() { render(); }\n",
    )
    .unwrap();
    std::fs::write(repo_dir.join("src/b.rs"), "pub fn helper() { RENDER(); }\n").unwrap();
    // Heavy dir must be skipped.
    std::fs::write(repo_dir.join("node_modules/pkg/index.js"), "render();\n").unwrap();
    // Binary file must be skipped and counted.
    std::fs::write(repo_dir.join("src/bin.dat"), [0xffu8, 0x00, 0xfe, 0x80]).unwrap();

    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let repo = create_build_repo(&conn, &proj.id, repo_dir.to_str().unwrap(), "").unwrap();

    // Whole-word case-sensitive matches only lines 1 and 3 in src/a.rs.
    let res = search_repo_files(&conn, &repo.id, "render", true, true, None).unwrap();
    assert!(!res.truncated);
    assert_eq!(res.files_scanned, 2);
    assert_eq!(res.files_skipped, 1);
    assert_eq!(res.hits.len(), 2);
    assert_eq!((res.hits[0].path.as_str(), res.hits[0].line, res.hits[0].col), ("src/a.rs", 1, 4));
    assert_eq!((res.hits[1].path.as_str(), res.hits[1].line, res.hits[1].col), ("src/a.rs", 3, 13));

    // Case-insensitive whole-word also picks up src/b.rs.
    let ci = search_repo_files(&conn, &repo.id, "render", true, false, None).unwrap();
    assert_eq!(ci.hits.len(), 3);

    // Substring match also picks up render_all.
    let sub = search_repo_files(&conn, &repo.id, "render", false, true, None).unwrap();
    assert_eq!(sub.hits.len(), 3);

    // Hit cap truncates cleanly.
    let capped = search_repo_files(&conn, &repo.id, "render", false, false, Some(2)).unwrap();
    assert!(capped.truncated);
    assert_eq!(capped.hits.len(), 2);

    // Validation + NotFound guards.
    assert_eq!(
        search_repo_files(&conn, &repo.id, "   ", true, true, None).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        search_repo_files(&conn, &repo.id, "a\nb", true, true, None).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        search_repo_files(&conn, "no-repo", "render", true, true, None).unwrap_err().kind,
        ErrorKind::NotFound
    );

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

// ---------- Async dev command runs (BN-8) ----------

use ngworkbench_lib::core::build_service::{cancel_dev_run, get_dev_run, start_dev_run};

#[test]
fn async_dev_run_streams_completes_and_persists_history_once() {
    let (p, base, proj, repo, conn) = dev_fixture("async-echo");
    let cmd = create_dev_command(&conn, &proj.id, &repo.id, "Say", "/bin/echo hello-async", "", None).unwrap();

    let started = start_dev_run(&conn, &cmd.id).unwrap();
    assert_eq!(started.command_id, cmd.id);
    assert_eq!(started.repo_id, repo.id);

    let mut snap = started;
    let mut persisted_count = 0;
    for _ in 0..100 {
        let (next, persisted) = get_dev_run(&conn, &snap.job_id).unwrap();
        if persisted {
            persisted_count += 1;
        }
        snap = next;
        if !snap.running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!snap.running);
    assert_eq!(snap.status, "completed");
    assert_eq!(snap.exit_code, Some(0));
    assert!(snap.output.contains("hello-async"));
    assert!(snap.run_id.is_some());
    assert_eq!(persisted_count, 1);

    // Polling again does not duplicate the recorded history row.
    let (again, persisted_again) = get_dev_run(&conn, &snap.job_id).unwrap();
    assert!(!persisted_again);
    assert_eq!(again.run_id, snap.run_id);
    let runs = list_dev_command_runs(&conn, &cmd.id, None).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].exit_code, Some(0));

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn async_dev_run_cancels_and_records_missing_program() {
    let (p, base, proj, repo, conn) = dev_fixture("async-cancel");
    let sleeper = create_dev_command(&conn, &proj.id, &repo.id, "Sleep", "/bin/sleep 10", "", Some(30)).unwrap();
    let started = start_dev_run(&conn, &sleeper.id).unwrap();
    let (cancelled, persisted) = cancel_dev_run(&conn, &started.job_id).unwrap();
    assert!(!cancelled.running);
    assert!(cancelled.cancelled);
    assert_eq!(cancelled.status, "cancelled");
    assert!(persisted);
    assert!(cancelled.run_id.is_some());

    // Missing program fails to start and still records a history row immediately.
    let missing = create_dev_command(
        &conn,
        &proj.id,
        &repo.id,
        "Missing",
        "ngw-definitely-no-such-bin-bn8",
        "",
        None,
    )
    .unwrap();
    let failed = start_dev_run(&conn, &missing.id).unwrap();
    assert!(!failed.running);
    assert_eq!(failed.status, "failed_to_start");
    assert!(failed.run_id.is_some());
    assert_eq!(list_dev_command_runs(&conn, &missing.id, None).unwrap().len(), 1);

    // Unknown job id -> NotFound.
    assert_eq!(get_dev_run(&conn, "no-such-job").unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(cancel_dev_run(&conn, "no-such-job").unwrap_err().kind, ErrorKind::NotFound);

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn repo_file_crud_creates_renames_lists_empty_dirs_and_trashes_safely() {
    use ngworkbench_lib::core::build_service::{
        create_repo_dir, create_repo_file, rename_repo_path, trash_repo_path_to,
    };

    let (p, base, _proj, repo, conn) = dev_fixture("file-crud");
    let trash_dir = base.join("fake-trash");

    // Create folder (empty folder appears in list_repo_files.dirs).
    assert_eq!(create_repo_dir(&conn, &repo.id, "src/empty_mod").unwrap(), "src/empty_mod");
    let list = list_repo_files(&conn, &repo.id).unwrap();
    assert!(list.dirs.contains(&"src/empty_mod".to_string()));
    assert_eq!(
        create_repo_dir(&conn, &repo.id, "src/empty_mod").unwrap_err().kind,
        ErrorKind::Conflict
    );

    // Create file with starter content; duplicate refused.
    let created = create_repo_file(&conn, &repo.id, "src/mod_a/hello.rs", "fn a() {}\n").unwrap();
    assert_eq!(created.path, "src/mod_a/hello.rs");
    assert_eq!(created.content, "fn a() {}\n");
    assert_eq!(
        create_repo_file(&conn, &repo.id, "src/mod_a/hello.rs", "x").unwrap_err().kind,
        ErrorKind::Conflict
    );

    // Rename file and folder; self-nesting and .git refused.
    assert_eq!(
        rename_repo_path(&conn, &repo.id, "src/mod_a/hello.rs", "src/mod_a/greet.rs").unwrap(),
        "src/mod_a/greet.rs"
    );
    assert_eq!(
        rename_repo_path(&conn, &repo.id, "src/mod_a", "src/mod_a/sub").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        rename_repo_path(&conn, &repo.id, ".git", "nope").unwrap_err().kind,
        ErrorKind::Validation
    );

    // Trash moves to trash_dir (never permanently deleted) with collision-free name.
    let trashed1 = trash_repo_path_to(&conn, &repo.id, "src/mod_a/greet.rs", &trash_dir).unwrap();
    assert!(std::path::Path::new(&trashed1).is_file());
    assert!(!std::path::Path::new(&repo.path).join("src/mod_a/greet.rs").exists());

    // Trashing a directory also works cleanly.
    let trashed_dir = trash_repo_path_to(&conn, &repo.id, "src/empty_mod", &trash_dir).unwrap();
    assert!(std::path::Path::new(&trashed_dir).is_dir());

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn repo_wide_replace_previews_applies_and_detects_conflicts() {
    use ngworkbench_lib::core::build_service::{
        apply_replace_in_repo, create_repo_file, preview_replace_in_repo, read_repo_file,
        RepoReplaceTarget,
    };

    let (p, base, _proj, repo, conn) = dev_fixture("repo-replace");
    create_repo_file(&conn, &repo.id, "src/one.rs", "let old_name = 1;\nlet old_name_two = 2;\n")
        .unwrap();
    create_repo_file(&conn, &repo.id, "src/two.ts", "const old_name = 'x';\n").unwrap();

    // Filter to *.rs + whole_word: only src/one.rs, 1 match (skips old_name_two and two.ts).
    let preview_rs = preview_replace_in_repo(
        &conn,
        &repo.id,
        "old_name",
        "new_name",
        true,
        true,
        Some("*.rs"),
        None,
    )
    .unwrap();
    assert_eq!(preview_rs.files.len(), 1);
    assert_eq!(preview_rs.files[0].path, "src/one.rs");
    assert_eq!(preview_rs.total_matches, 1);

    // Preview across all files.
    let preview_all = preview_replace_in_repo(
        &conn,
        &repo.id,
        "old_name",
        "new_name",
        true,
        true,
        None,
        None,
    )
    .unwrap();
    assert_eq!(preview_all.files.len(), 2);

    // Simulate external edit on src/two.ts after preview.
    std::fs::write(
        std::path::Path::new(&repo.path).join("src/two.ts"),
        "const old_name = 'externally changed';\n",
    )
    .unwrap();

    let targets: Vec<RepoReplaceTarget> = preview_all
        .files
        .iter()
        .map(|f| RepoReplaceTarget {
            path: f.path.clone(),
            expected_mtime: f.mtime,
            expected_size: f.size_bytes,
        })
        .collect();
    let applied = apply_replace_in_repo(
        &conn,
        &repo.id,
        "old_name",
        "new_name",
        true,
        true,
        &targets,
    )
    .unwrap();
    assert_eq!(applied.files_updated, 1);
    assert_eq!(applied.replacements_applied, 1);
    assert_eq!(applied.conflicts, vec!["src/two.ts".to_string()]);

    let one_after = read_repo_file(&conn, &repo.id, "src/one.rs").unwrap();
    assert_eq!(one_after.content, "let new_name = 1;\nlet old_name_two = 2;\n");
    let two_after = read_repo_file(&conn, &repo.id, "src/two.ts").unwrap();
    assert!(two_after.content.contains("externally changed"));

    drop(conn);
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_dir_all(&base);
}
