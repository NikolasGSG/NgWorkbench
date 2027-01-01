//! Build studio pure-rule tests (Stage D): Git parsers, dev-command
//! tokenizing, commit matching, VS Code argv, record validation.

use ngworkbench_lib::core::build::{
    parse_dev_command, parse_git_log, parse_git_status_porcelain_z,
    parse_release_checks, repo_display_name, serialize_release_checks,
    suggest_commit_tasks, validate_commit_hash, validate_repo_path,
    validate_working_dir, vscode_open_args, BuildRelease, CommitLink, DevCommand,
    GitCommit, GitFileCategory, MatchRule, ReleaseCheck, SuggestionTask,
};
use ngworkbench_lib::error::ErrorKind;

fn commit(subject: &str) -> GitCommit {
    GitCommit {
        hash: "0123456789abcdef0123456789abcdef01234567".to_string(),
        short_hash: "0123456".to_string(),
        committed_at: 1_700_000_000_000,
        author: "Ada".to_string(),
        subject: subject.to_string(),
    }
}

// ---------- Git status parsing ----------

#[test]
fn status_parses_branch_header_with_upstream_and_counts() {
    let out = "## main...origin/main [ahead 2, behind 1]\0 M src/main.rs\0";
    let st = parse_git_status_porcelain_z(out, "repo1").unwrap();
    assert_eq!(st.branch.as_deref(), Some("main"));
    assert!(!st.detached);
    assert_eq!(st.upstream.as_deref(), Some("origin/main"));
    assert_eq!((st.ahead, st.behind), (2, 1));
    assert_eq!(st.files.len(), 1);
    assert_eq!(st.files[0].path, "src/main.rs");
    assert_eq!(st.files[0].category, GitFileCategory::Unstaged);
}

#[test]
fn status_categories_cover_staged_both_untracked_and_conflicts() {
    let out = concat!(
        "## dev\0",
        "M  staged.txt\0",
        " M unstaged.txt\0",
        "MM both.txt\0",
        "?? new.txt\0",
        "UU clash.txt\0",
        "AA added.txt\0",
    );
    let st = parse_git_status_porcelain_z(out, "r").unwrap();
    let cats: Vec<GitFileCategory> = st.files.iter().map(|f| f.category).collect();
    assert_eq!(
        cats,
        vec![
            GitFileCategory::Staged,
            GitFileCategory::Unstaged,
            GitFileCategory::StagedAndUnstaged,
            GitFileCategory::Untracked,
            GitFileCategory::Conflicted,
            GitFileCategory::Conflicted,
        ]
    );
    assert_eq!(st.branch.as_deref(), Some("dev"));
    assert_eq!(st.upstream, None);
    assert_eq!((st.ahead, st.behind), (0, 0));
}

#[test]
fn status_rename_takes_orig_path_from_next_segment() {
    let out = "## main\0R  new name.txt\0old name.txt\0";
    let st = parse_git_status_porcelain_z(out, "r").unwrap();
    assert_eq!(st.files.len(), 1);
    assert_eq!(st.files[0].path, "new name.txt");
    assert_eq!(st.files[0].orig_path.as_deref(), Some("old name.txt"));
    assert_eq!(st.files[0].category, GitFileCategory::Staged);
}

#[test]
fn status_detached_and_no_commits_headers() {
    let detached = parse_git_status_porcelain_z("## HEAD (no branch)\0", "r").unwrap();
    assert!(detached.detached);
    assert_eq!(detached.branch, None);

    let fresh = parse_git_status_porcelain_z("## No commits yet on main\0A  a.txt\0", "r").unwrap();
    assert_eq!(fresh.branch.as_deref(), Some("main"));
    assert!(!fresh.detached);
    assert_eq!(fresh.files[0].category, GitFileCategory::Staged);
}

#[test]
fn status_rejects_malformed_entries() {
    let err = parse_git_status_porcelain_z("x\0", "r").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = parse_git_status_porcelain_z("MM\0", "r").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn log_parses_records_with_separators_and_unicode() {
    let out = concat!(
        "abc1234\u{1f}abc1234\u{1f}1700000000\u{1f}Zoë Dev\u{1f}fix: a | b, café\u{1e}\n",
        "def5678\u{1f}def5678\u{1f}1699990000\u{1f}Bob\u{1f}feat: thing\u{1e}\0",
        "\n",
    );
    let commits = parse_git_log(out).unwrap();
    assert_eq!(commits.len(), 2);
    assert_eq!(commits[0].hash, "abc1234");
    assert_eq!(commits[0].committed_at, 1_700_000_000_000);
    assert_eq!(commits[0].author, "Zoë Dev");
    assert_eq!(commits[0].subject, "fix: a | b, café");
    assert_eq!(commits[1].subject, "feat: thing");
}

#[test]
fn log_empty_output_is_empty_and_bad_record_is_refused() {
    assert!(parse_git_log("").unwrap().is_empty());
    let err = parse_git_log("only-one-field\u{1e}").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = parse_git_log("h\u{1f}s\u{1f}soon\u{1f}a\u{1f}subj\u{1e}").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

// ---------- Dev command tokenizing ----------

#[test]
fn command_tokenizes_plain_and_quoted_args() {
    assert_eq!(
        parse_dev_command("cargo test --lib").unwrap(),
        vec!["cargo", "test", "--lib"]
    );
    assert_eq!(
        parse_dev_command("echo \"hello world\" 'single quoted'").unwrap(),
        vec!["echo", "hello world", "single quoted"]
    );
    assert_eq!(
        parse_dev_command(r#"echo "say \"hi\"" a\ b"#).unwrap(),
        vec!["echo", r#"say "hi""#, "a b"]
    );
    assert_eq!(
        parse_dev_command("pre\"mid\"post").unwrap(),
        vec!["premidpost"]
    );
    // Operators inside quotes are literal data, not shell syntax.
    assert_eq!(
        parse_dev_command("echo \"a;b | c && d\"").unwrap(),
        vec!["echo", "a;b | c && d"]
    );
}

#[test]
fn command_refuses_shell_operators_and_bad_shapes() {
    for bad in [
        "npm test && npm run lint",
        "npm test; echo done",
        "cat file | grep x",
        "echo hi > out.txt",
        "echo `whoami`",
        "echo $(whoami)",
        "echo a&b",
        "echo \"unterminated",
        "echo 'unterminated",
        "echo trailing\\",
        "",
        "   ",
    ] {
        let err = parse_dev_command(bad).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation, "input: {bad:?}");
    }
    assert_eq!(
        parse_dev_command("one two\nthree").unwrap_err().kind,
        ErrorKind::Validation
    );
    let many = vec!["x"; 33].join(" ");
    assert_eq!(parse_dev_command(&many).unwrap_err().kind, ErrorKind::Validation);
    let long_token = format!("echo {}", "y".repeat(513));
    assert_eq!(parse_dev_command(&long_token).unwrap_err().kind, ErrorKind::Validation);
    let long_cmd = format!("echo {}", "y".repeat(2001));
    assert_eq!(parse_dev_command(&long_cmd).unwrap_err().kind, ErrorKind::Validation);
}

// ---------- Working dir + repo path + hash ----------

#[test]
fn working_dir_normalizes_and_rejects_escapes() {
    assert_eq!(validate_working_dir("").unwrap(), "");
    assert_eq!(validate_working_dir(".").unwrap(), "");
    assert_eq!(validate_working_dir("crates/app/").unwrap(), "crates/app");
    assert_eq!(validate_working_dir("./a//b").unwrap(), "a/b");
    for bad in ["/abs", "../up", "a/../b", "a\\b"] {
        assert_eq!(validate_working_dir(bad).unwrap_err().kind, ErrorKind::Validation, "{bad}");
    }
}

#[test]
fn repo_path_must_be_absolute_and_display_name_is_last_component() {
    assert!(validate_repo_path("/home/me/repo").is_ok());
    for bad in ["relative/repo", "", "  "] {
        assert_eq!(validate_repo_path(bad).unwrap_err().kind, ErrorKind::Validation, "{bad:?}");
    }
    assert_eq!(repo_display_name("/home/me/my-repo/"), "my-repo");
    assert_eq!(repo_display_name("/repo"), "repo");
    assert_eq!(repo_display_name("plain"), "plain");
}

#[test]
fn commit_hash_normalizes_case_and_rejects_non_hex() {
    assert_eq!(validate_commit_hash("ABCDEF12").unwrap(), "abcdef12");
    assert_eq!(validate_commit_hash("0123456789abcdef0123456789abcdef01234567").unwrap().len(), 40);
    for bad in ["abc", "zzzzzzz", "01234 678", ""] {
        assert_eq!(validate_commit_hash(bad).unwrap_err().kind, ErrorKind::Validation, "{bad:?}");
    }
}

// ---------- Commit matching ----------

#[test]
fn matching_by_task_id_full_and_short_tag() {
    let id = "12345678-aaaa-bbbb-cccc-dddddddddddd".to_string();
    let tasks = vec![SuggestionTask { id: id.clone(), title: "Write docs".to_string() }];
    let full = suggest_commit_tasks(
        &[commit(&format!("work on {id}"))],
        &tasks,
        MatchRule::TaskIdInSubject,
    );
    assert_eq!(full.len(), 1);
    assert_eq!(full[0].task_id, id);
    assert_eq!(full[0].matched_by, MatchRule::TaskIdInSubject);

    // The tag is the LAST 8 chars of the id (UUIDv7 tails are random; the
    // prefix is a shared timestamp and would collide across tasks).
    let tagged = suggest_commit_tasks(
        &[commit("fix bug #dddddddd")],
        &tasks,
        MatchRule::TaskIdInSubject,
    );
    assert_eq!(tagged.len(), 1);

    // The old prefix form must NOT match.
    let prefix_miss = suggest_commit_tasks(
        &[commit("fix bug #12345678")],
        &tasks,
        MatchRule::TaskIdInSubject,
    );
    assert!(prefix_miss.is_empty());

    // Two tasks sharing a UUIDv7 timestamp prefix never cross-match.
    let twin = SuggestionTask {
        id: "12345678-aaaa-bbbb-cccc-eeeeeeeeeeee".to_string(),
        title: "Other".to_string(),
    };
    let both = vec![tasks[0].clone(), twin.clone()];
    let one = suggest_commit_tasks(
        &[commit("fix bug #dddddddd")],
        &both,
        MatchRule::TaskIdInSubject,
    );
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].task_id, id);
}

#[test]
fn matching_by_title_is_case_insensitive_and_manual_suggests_nothing() {
    let tasks = vec![SuggestionTask {
        id: "t1".to_string(),
        title: "Write the Docs".to_string(),
    }];
    let hits = suggest_commit_tasks(
        &[commit("WRITE THE DOCS for v1")],
        &tasks,
        MatchRule::TitleInSubject,
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].matched_by, MatchRule::TitleInSubject);

    assert!(suggest_commit_tasks(&[commit("Write the Docs")], &tasks, MatchRule::Manual).is_empty());
    // Empty titles never match.
    let blank = vec![SuggestionTask { id: "t2".to_string(), title: "  ".to_string() }];
    assert!(suggest_commit_tasks(&[commit("anything")], &blank, MatchRule::TitleInSubject).is_empty());
}

#[test]
fn suggestions_dedupe_and_keep_commit_order() {
    let tasks = vec![
        SuggestionTask { id: "a1".to_string(), title: "Alpha".to_string() },
        SuggestionTask { id: "a2".to_string(), title: "Alpha".to_string() },
    ];
    let mut c2 = commit("alpha work");
    c2.hash = "fedcba9876543210fedcba9876543210fedcba98".to_string();
    let hits = suggest_commit_tasks(&[commit("alpha work"), c2], &tasks, MatchRule::TitleInSubject);
    assert_eq!(hits.len(), 4);
    assert_eq!(hits[0].task_id, "a1");
    assert_eq!(hits[1].task_id, "a2");
}

// ---------- VS Code argv ----------

#[test]
fn vscode_args_cover_folder_file_and_line() {
    assert_eq!(
        vscode_open_args("/repo", None, None),
        vec!["-r", "/repo"]
    );
    assert_eq!(
        vscode_open_args("/repo", Some("/repo/src/main.rs"), None),
        vec!["-r", "/repo/src/main.rs"]
    );
    assert_eq!(
        vscode_open_args("/repo", Some("/repo/src/main.rs"), Some(42)),
        vec!["-r", "--goto", "/repo/src/main.rs:42"]
    );
    // Line 1 (or 0) is a plain file open, never :0/:1.
    assert_eq!(
        vscode_open_args("/repo", Some("/repo/f.rs"), Some(1)),
        vec!["-r", "/repo/f.rs"]
    );
    assert_eq!(
        vscode_open_args("/repo", Some("/repo/f.rs"), Some(0)),
        vec!["-r", "/repo/f.rs"]
    );
}

// ---------- Record validation ----------

#[test]
fn dev_command_record_validates_timeout_and_parses() {
    let ok = DevCommand::new("p1", "r1", "Tests", "cargo test", " crates/core ", 120).unwrap();
    assert_eq!(ok.working_dir, "crates/core");
    ok.validate().unwrap();

    let shell = DevCommand::new("p1", "r1", "Bad", "cargo test && echo hi", "", 120).unwrap();
    assert_eq!(shell.validate().unwrap_err().kind, ErrorKind::Validation);

    let slow = DevCommand::new("p1", "r1", "Slow", "cargo test", "", 0).unwrap();
    assert_eq!(slow.validate().unwrap_err().kind, ErrorKind::Validation);
    let slower = DevCommand::new("p1", "r1", "Slow", "cargo test", "", 601).unwrap();
    assert_eq!(slower.validate().unwrap_err().kind, ErrorKind::Validation);
}

#[test]
fn commit_link_normalizes_hash() {
    let link = CommitLink::new("r1", "t1", "ABCDEF1234567890", "  subject  ", MatchRule::Manual).unwrap();
    assert_eq!(link.commit_hash, "abcdef1234567890");
    assert_eq!(link.subject, "subject");
    link.validate().unwrap();
    let bad = CommitLink::new("r1", "t1", "nope", "", MatchRule::Manual).unwrap_err();
    assert_eq!(bad.kind, ErrorKind::Validation);
}

#[test]
fn release_checks_round_trip_and_refuse_bad_shapes() {
    let checks = vec![
        ReleaseCheck { label: "  Tests pass ".to_string(), done: true },
        ReleaseCheck { label: "Notes updated".to_string(), done: false },
    ];
    let json = serialize_release_checks(&checks).unwrap();
    let parsed = parse_release_checks(&json).unwrap();
    assert_eq!(parsed[0].label, "Tests pass");
    assert!(parsed[0].done);
    assert!(!parsed[1].done);

    assert!(parse_release_checks("").unwrap().is_empty());
    assert_eq!(parse_release_checks("not json").unwrap_err().kind, ErrorKind::Validation);
    assert_eq!(parse_release_checks(r#"[{"label":"  ","done":false}]"#).unwrap_err().kind, ErrorKind::Validation);
    let too_many = vec![ReleaseCheck { label: "x".to_string(), done: false }; 51];
    assert_eq!(serialize_release_checks(&too_many).unwrap_err().kind, ErrorKind::Validation);
}

#[test]
fn release_record_defaults_to_planned_with_empty_checks() {
    let rel = BuildRelease::new("p1", None, "1.2.0", "changes", "known").unwrap();
    assert_eq!(rel.status.as_str(), "planned");
    assert_eq!(rel.released_at, None);
    rel.validate().unwrap();
    let blank = BuildRelease::new("p1", None, "  ", "", "").unwrap();
    assert_eq!(blank.validate().unwrap_err().kind, ErrorKind::Validation);
}

// ---------- Repo file surface helpers (BN-1) ----------

use ngworkbench_lib::core::build::{
    encode_build_file_tab_id, parse_build_file_tab_id, repo_path_is_heavy,
};

#[test]
fn heavy_dirs_are_detected_by_segment() {
    assert!(repo_path_is_heavy("node_modules/react/index.js"));
    assert!(repo_path_is_heavy("crates/app/target/debug/app"));
    assert!(repo_path_is_heavy("src/__pycache__/x.pyc"));
    assert!(!repo_path_is_heavy("src/main.rs"));
    assert!(!repo_path_is_heavy("build.rs")); // a file named build.rs is fine
    assert!(!repo_path_is_heavy("src/build-tools/run.sh"));
}

#[test]
fn build_file_tab_id_round_trips() {
    let encoded = encode_build_file_tab_id("repo-uuid-1", "src/deep/file.rs");
    assert_eq!(encoded, "repo-uuid-1::src/deep/file.rs");
    assert_eq!(
        parse_build_file_tab_id(&encoded),
        Some(("repo-uuid-1".to_string(), "src/deep/file.rs".to_string()))
    );
    // A path containing "::" survives (split on the first separator only).
    let tricky = encode_build_file_tab_id("r1", "a::b.txt");
    assert_eq!(
        parse_build_file_tab_id(&tricky),
        Some(("r1".to_string(), "a::b.txt".to_string()))
    );
    assert_eq!(parse_build_file_tab_id("no-separator"), None);
    assert_eq!(parse_build_file_tab_id("::path"), None);
    assert_eq!(parse_build_file_tab_id("repo::"), None);
}

// ---------- Unified diff parsing (BN-5) ----------

use ngworkbench_lib::core::build::{parse_unified_diff, DiffLineKind};

#[test]
fn diff_parses_modified_added_deleted_and_binary_files() {
    let out = concat!(
        "diff --git a/src/main.rs b/src/main.rs\n",
        "index 111..222 100644\n",
        "--- a/src/main.rs\n",
        "+++ b/src/main.rs\n",
        "@@ -1,3 +1,3 @@ fn main() {\n",
        " fn main() {\n",
        "-    old_line();\n",
        "+    new_line();\n",
        " }\n",
        "\\ No newline at end of file\n",
        "diff --git a/new.txt b/new.txt\n",
        "new file mode 100644\n",
        "--- /dev/null\n",
        "+++ b/new.txt\n",
        "@@ -0,0 +1 @@\n",
        "+hello\n",
        "diff --git a/gone.txt b/gone.txt\n",
        "deleted file mode 100644\n",
        "--- a/gone.txt\n",
        "+++ /dev/null\n",
        "@@ -1 +0,0 @@\n",
        "-bye\n",
        "diff --git a/logo.png b/logo.png\n",
        "Binary files a/logo.png and b/logo.png differ\n",
    );
    let files = parse_unified_diff(out);
    assert_eq!(files.len(), 4);

    let modified = &files[0];
    assert_eq!(modified.old_path, "src/main.rs");
    assert_eq!(modified.new_path, "src/main.rs");
    assert_eq!(modified.change_kind, "modified");
    assert!(!modified.binary);
    assert_eq!(modified.hunks.len(), 1);
    let hunk = &modified.hunks[0];
    assert_eq!((hunk.old_start, hunk.old_len, hunk.new_start, hunk.new_len), (1, 3, 1, 3));
    let kinds: Vec<DiffLineKind> = hunk.lines.iter().map(|l| l.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![DiffLineKind::Context, DiffLineKind::Del, DiffLineKind::Add, DiffLineKind::Context]
    );
    assert_eq!(hunk.lines[1].text, "    old_line();");

    assert_eq!(files[1].change_kind, "added");
    assert_eq!(files[1].old_path, "/dev/null");
    assert_eq!(files[1].new_path, "new.txt");
    assert_eq!(files[2].change_kind, "deleted");
    assert_eq!(files[2].new_path, "/dev/null");
    assert!(files[3].binary);
    assert!(files[3].hunks.is_empty());
}

#[test]
fn diff_empty_and_garbage_inputs_yield_no_files() {
    assert!(parse_unified_diff("").is_empty());
    assert!(parse_unified_diff("random text\nmore text\n").is_empty());
    // Single-line counts without ",len" parse as len 1.
    let files = parse_unified_diff("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -5 +5 @@\n-a\n+b\n");
    assert_eq!(files[0].hunks[0].old_len, 1);
    assert_eq!(files[0].hunks[0].new_len, 1);
}

// ---------- Git blame + repo text search (BN-7) ----------

use ngworkbench_lib::core::build::{
    find_text_match_column, line_contains_whole_word, parse_git_blame, truncate_chars,
};

#[test]
fn blame_parses_porcelain_repeated_commits_and_unicode() {
    let h1 = "1111111111111111111111111111111111111111";
    let h2 = "2222222222222222222222222222222222222222";
    let raw = format!(
        "{h1} 1 1 2\n\
         author Ada Lovelace\n\
         author-time 1700000000\n\
         summary Initial commit\n\
         filename src/lib.rs\n\
         \tfn greet() {{\n\
         {h1} 2 2\n\
         \t    let msg = \"æøå — {h2} 1 2\";\n\
         {h2} 3 3 1\n\
         author Grace Hopper\n\
         author-time 1700003600\n\
         summary Fix greeting\n\
         filename src/lib.rs\n\
         \t}}\n"
    );
    let parsed = parse_git_blame(&raw);
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[0].line, 1);
    assert_eq!(parsed[0].author, "Ada Lovelace");
    assert_eq!(parsed[0].author_time, 1_700_000_000_000);
    assert_eq!(parsed[0].summary, "Initial commit");
    assert_eq!(parsed[0].content, "fn greet() {");

    // Repeated commit in porcelain omits metadata headers; parser carries them forward.
    assert_eq!(parsed[1].line, 2);
    assert_eq!(parsed[1].commit_hash, h1);
    assert_eq!(parsed[1].author, "Ada Lovelace");
    assert_eq!(parsed[1].author_time, 1_700_000_000_000);
    assert_eq!(parsed[1].summary, "Initial commit");
    assert!(parsed[1].content.contains("æøå"));

    assert_eq!(parsed[2].line, 3);
    assert_eq!(parsed[2].author, "Grace Hopper");
    assert_eq!(parsed[2].summary, "Fix greeting");

    assert!(parse_git_blame("").is_empty());
}

#[test]
fn text_search_whole_word_case_and_unicode() {
    assert!(line_contains_whole_word("let count = count_all + count;", "count"));
    assert!(!line_contains_whole_word("let counter = count_all;", "count"));
    assert_eq!(find_text_match_column("let counter = count;", "count", true, true), Some(15));
    assert_eq!(find_text_match_column("let counter = count;", "count", false, true), Some(5));
    assert_eq!(find_text_match_column("let Count = 1;", "count", true, false), Some(5));
    assert_eq!(find_text_match_column("let Count = 1;", "count", true, true), None);
    // Multi-byte UTF-8 match and non-boundary skip never panic.
    assert_eq!(find_text_match_column("let café_x = café;", "café", true, true), Some(14));
    assert_eq!(find_text_match_column("anything", "", true, true), None);
    assert_eq!(truncate_chars("æøådef", 3), "æøå…");
    assert_eq!(truncate_chars("abc", 5), "abc");
}

// ---------- AI chat pure helpers (BN-9) ----------

use ngworkbench_lib::core::build::{
    build_ai_user_wire_content, format_attachment_summary, parse_openai_chat_reply,
    validate_ai_api_key, validate_ai_base_url, validate_ai_model, validate_ai_send_input,
    AiAttachmentInput,
};

#[test]
fn ai_base_url_and_model_validation_checks_scheme_host_loopback_and_creds() {
    let (url, host, loopback) = validate_ai_base_url("https://api.openai.com/v1/").unwrap();
    assert_eq!(url, "https://api.openai.com/v1");
    assert_eq!(host, "api.openai.com");
    assert!(!loopback);

    let (local_url, local_host, is_local) =
        validate_ai_base_url("http://localhost:11434/v1").unwrap();
    assert_eq!(local_url, "http://localhost:11434/v1");
    assert_eq!(local_host, "localhost");
    assert!(is_local);

    assert!(validate_ai_base_url("http://127.0.0.1:8080/v1").unwrap().2);
    assert!(validate_ai_base_url("http://[::1]:8080/v1").unwrap().2);

    for bad in [
        "",
        "ftp://example.com",
        "api.openai.com/v1",
        "https://user:pass@api.openai.com/v1",
        "https://api.openai.com /v1",
        "https://",
    ] {
        assert_eq!(validate_ai_base_url(bad).unwrap_err().kind, ErrorKind::Validation);
    }

    assert_eq!(validate_ai_model(" gpt-4o-mini ").unwrap(), "gpt-4o-mini");
    assert_eq!(validate_ai_model("   ").unwrap_err().kind, ErrorKind::Validation);
    assert_eq!(validate_ai_api_key("sk-test-123").unwrap(), "sk-test-123");
    assert_eq!(validate_ai_api_key("sk-bad\nkey").unwrap_err().kind, ErrorKind::Validation);
}

#[test]
fn ai_wire_content_attachment_summary_and_openai_reply_parser() {
    let atts = vec![AiAttachmentInput {
        label: "src/main.rs:1-3".to_string(),
        content: "fn main() {}".to_string(),
    }];
    let (prompt, clean) = validate_ai_send_input("  Explain this  ", &atts).unwrap();
    assert_eq!(prompt, "Explain this");
    let wire = build_ai_user_wire_content(&prompt, &clean);
    assert!(wire.contains("--- Attached context: src/main.rs:1-3 ---"));
    assert!(wire.contains("fn main() {}"));
    assert!(wire.ends_with("Explain this"));
    assert_eq!(format_attachment_summary(&clean), "src/main.rs:1-3 (12 chars)");
    assert_eq!(format_attachment_summary(&[]), "none");

    let ok_json = r#"{"choices":[{"message":{"role":"assistant","content":"Here is why."}}]}"#;
    assert_eq!(parse_openai_chat_reply(ok_json).unwrap(), "Here is why.");

    let err_json = r#"{"error":{"message":"invalid model"}}"#;
    let err = parse_openai_chat_reply(err_json).unwrap_err();
    assert_eq!(err.kind, ErrorKind::IntegrationUnavailable);
    assert!(err.message.contains("invalid model"));

    assert_eq!(
        parse_openai_chat_reply("{}").unwrap_err().kind,
        ErrorKind::IntegrationUnavailable
    );
}

#[test]
fn repo_relative_path_validation_blocks_git_traversal_and_bad_shapes() {
    use ngworkbench_lib::core::build::{path_matches_filter, validate_repo_relative_path};

    assert_eq!(
        validate_repo_relative_path(" src/utils/helper.rs ").unwrap(),
        "src/utils/helper.rs"
    );
    assert_eq!(validate_repo_relative_path("README.md").unwrap(), "README.md");

    for bad in [
        "",
        "   ",
        "/etc/passwd",
        "src/",
        "src\\file.rs",
        "src//file.rs",
        "../outside.rs",
        "src/../secret.rs",
        "./main.rs",
        ".git",
        ".GIT/config",
        "nested/.git/hooks/pre-commit",
        "bad\nname.rs",
    ] {
        assert_eq!(
            validate_repo_relative_path(bad).unwrap_err().kind,
            ErrorKind::Validation,
            "expected Validation for {bad:?}"
        );
    }

    assert!(path_matches_filter("src/main.rs", None));
    assert!(path_matches_filter("src/main.rs", Some("  ")));
    assert!(path_matches_filter("src/main.rs", Some("*.rs, *.ts")));
    assert!(!path_matches_filter("src/main.py", Some("*.rs, *.ts")));
    assert!(path_matches_filter("src/studios/build/CodeView.tsx", Some("studios/build")));
    assert!(path_matches_filter("src/studios/build/CodeView.tsx", Some("src/*.tsx")));
}

#[test]
fn replace_text_preserves_line_endings_whole_word_and_unicode() {
    use ngworkbench_lib::core::build::replace_text_in_content;

    let src = "let foo = foo_bar + foo;\r\n// café FOO\nlast foo";
    let (out, count, previews) = replace_text_in_content(src, "foo", "baz", true, true, 10);
    assert_eq!(count, 3);
    assert_eq!(out, "let baz = foo_bar + baz;\r\n// café FOO\nlast baz");
    assert_eq!(previews.len(), 2);
    assert_eq!(previews[0].0, 1);
    assert_eq!(previews[1].0, 3);

    // Case-insensitive, non-whole-word, preview cap = 1
    let (out_ci, count_ci, previews_ci) =
        replace_text_in_content(src, "foo", "X", false, false, 1);
    assert_eq!(count_ci, 5);
    assert_eq!(out_ci, "let X = X_bar + X;\r\n// café X\nlast X");
    assert_eq!(previews_ci.len(), 1);
}
