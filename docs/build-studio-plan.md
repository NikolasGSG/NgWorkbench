# NgWorkbench — Build Studio Plan (Stage D)

Status: **COMPLETE (BLD-1…BLD-9, 2026-12-30) — owner visual/`tauri:dev` acceptance pending.**
Owner decisions (2026-12-30, asked before coding because the docs left these open):
O-07 = coordinated VS Code window via the `code` CLI (no embedding, no extension bridge);
dev commands run in-app with per-run consent, argv-only execution, bounded output;
a linked repo may be any absolute local path (canonicalized, `.git` required);
Git is read with a read-only `git` subprocess (fixed argv, no network, no writes);
schema = one forward-only migration (approved as `0009_build_studio.sql`; the
parallel Research session claimed 0009 first on 2026-12-30, so Build ships as
`0010_build_studio.sql` — editors' planned 0009–0012 append after both, §9 H5).
Companion: `docs/build-studio-progress.md` (checkpoints), `docs/BUILD-USAGE.md` (user guide).
Baseline at plan time (other session's uncommitted work in tree): editors plan cites
cargo 242 passed / vitest 271 passed at E1 checkpoint; at the moment of writing a
parallel Research session is mid-flight (`core/research.rs` not yet registered, so
`cargo check` currently fails in *their* files — re-verified per slice).

## 1. Goals, non-goals, fit

### Goals
Implement FULL-APP-PLAN §2.4 (Build studio, vision Stage 5) end to end:
1. Repository links — associate a local Git repo with a project without moving it.
2. Git status panel — branch (+upstream/ahead/behind, detached), changed files by
   category (staged / unstaged / untracked / conflicted), recent commits.
3. Commit-to-task links — manual linking plus explicit user-chosen matching rules
   that only ever *suggest*; a human confirms every link.
4. Open in VS Code — coordinated companion window: repo folder, selected file
   (with line), with project/task context shown as the return-navigation reference.
5. VS Code status — installed/not-found detection with an honest fallback.
6. Dev commands — stored build/test/run commands, executed in-app only after a
   per-run consent dialog showing the exact argv and working directory, with
   timeout and output caps and a stored run history.
7. Issue/bug tracker — reproduction steps, severity, environment, linked task/repo.
8. Release tracker — versions, status, changes, known issues, release checks.
9. Code snippets and development-environment notes, searchable in the UI.

### Non-goals (explicit)
- No embedded editor and no VS Code embedding claim (D-003, O-07); no extension bridge.
- No Git writes of any kind: no add/commit/push/pull/fetch/branch/checkout/stash.
  No network code at all (D-038 local-only). `git` is invoked read-only.
- No shell: dev commands are tokenized to argv and executed directly; shell
  operators (`;`, `&&`, `|`, `>`, `$(…)`, backticks, …) are refused at save and run.
- No new dependencies (Rust or npm); no new file formats (see §6); repos are never
  moved, copied, or modified by linking/deleting a link (row soft-delete only).
- No workspace tabs for Build records this pass (no shell edits; §9 handoffs).
- No credential, machine, network, or firewall actions; no commits/pushes.

### Fit with the studio pattern
Build follows the delivered Plan (Stage A) and Create (Stage B) slice pattern:
pure Rust module (validation, parsers, builders) → append-only repository section →
service module (`build_service.rs`) owning validation/orchestration/subprocess →
thin commands in `commands/mod.rs` emitting `workspace-changed` → DTO mirrors in
`core-api/types.ts` → pure TS formatters with Vitest → React views in
`src/studios/build/`. The studio registers only through the existing manifest
(`src/studios/index.ts`, id `build`, order 4 — already registered); `WorkArea`
already renders it when no artifact tab is active. No studio→studio imports:
task references use `openArtifact({entity_type:'task', …})` from workspace context.

## 2. How Build uses the shared shell (no duplication)

| Shared feature | How Build uses it |
|---|---|
| Studio manifest / sidebar / Cmd+4 | Existing `build` registration; nav, shortcut map (D-032) unchanged. |
| Active project context | `useWorkspace().activeProjectId`; no project → placeholder text (Plan pattern). Views refetch when it changes. |
| Artifact tabs | Not used for Build records (see non-goals). Task links open the existing `task` tab via `openArtifact`. |
| Dirty guards | Not registered: Build forms are inline create/edit forms, not tab editors; nothing unloads unsaved text on navigation (same as Plan views). |
| Command palette (Cmd+K) | Shell-owned; Build adds no palette items this pass (palette file is off-limits; handoff H2). "Go to Build" already works via the studio list. |
| Inspector | Unchanged (handoff H3). Build lists show task titles/status inline instead. |
| `workspace-changed` | Every mutation command emits it; every Build view subscribes via `onEvent(WORKSPACE_CHANGED_EVENT, …)` and refetches (Plan pattern), so two windows stay in sync. |
| Typed errors | `errorMessage()` + `role="alert"` regions; backend uses Validation/NotFound/Conflict/Io/IntegrationUnavailable (P-11). Status is always shape+text, never colour alone. |
| Design tokens | Only existing `--color-*`/`--space-*`/`--font-*` custom properties. Styles live in `src/studios/build/build.css`, imported by the studio, because `src/design/shell.css` is frozen for the parallel session (handoff H4). |

## 3. Feature specification

Notation per feature: user flow · frontend · pure modules · backend · schema ·
DTOs · events · tests · acceptance. Rust pure module is `core/build.rs`;
service is `core/build_service.rs`; repository functions are appended to
`core/repositories.rs` under a `Build studio` banner; TS pure module is
`src/studios/build/build-format.ts`. All mutations emit `workspace-changed`;
read-only commands (status, suggestions, vscode status) do not.

Limits (defined once, mirrored Rust + TS): repo path ≤ 1024 chars; titles ≤ 120;
issue/release/snippet text fields ≤ 8192 chars except snippet code ≤ 32768;
dev-command string ≤ 2000 chars, ≤ 32 argv tokens, token ≤ 512 chars;
dev-command timeout default 120 s, range 1–600 s; stored run output ≤ 64 KiB
(head kept, truncation flagged); live run capture ≤ 256 KiB; git subprocess
timeout 10 s, output ≤ 1 MiB; recent commits shown ≤ 20; commit hash hex 7–40.

### F1 Repository links (BLD-3)
- Flow: Repositories view → paste/type absolute repo path (+optional name) →
  backend canonicalizes, requires an existing folder containing `.git`
  (directory, or file for worktrees/submodules), derives the name from the
  folder name when blank → row listed with path, branch summary, actions.
  Delete = two-step inline confirm, soft-deletes the row only; files untouched.
- Frontend: `RepositoriesView.tsx` (form, list, delete confirm, Refresh).
- Pure: `validate_repo_path` (absolute, no NUL/newline, length), name derivation.
- Backend: `build_service::create_repo` (project live check; canonicalize;
  `.git` exists; live-duplicate canonical path per project → `Conflict`),
  `list_repos`, `delete_repo` (soft).
- Schema: `build_repo` (§6). DTO `BuildRepo`. Commands: `create_build_repo`,
  `list_build_repos`, `delete_build_repo`.
- Tests: pure path/name tests; DB+disk tests with a temp repo dir containing
  `.git` (valid, missing `.git`, relative path, unknown/deleted project,
  duplicate path, delete keeps files, list excludes soft-deleted).
- Acceptance: headless gates; `tauri:dev` owner check: link a real repo, see it
  listed, delete the link, confirm the folder is untouched on disk.

### F2 Git status panel (BLD-3)
- Flow: select a repo → panel loads branch, ahead/behind, detached HEAD hash,
  changed-file counts/list, recent commits. **Refresh** re-runs git. A missing
  repo folder, non-repo, or missing `git` binary shows a typed alert, never a
  fake-empty panel.
- Frontend: `GitStatusPanel.tsx` inside `RepositoriesView`.
- Pure: parsers for `git status --porcelain=v1 -z --branch` (header `## …`,
  XY codes, rename pairs, conflict codes `DD AU UD UA DU AA UU`) and for
  `git log -z --format=…` (unit/record separators; hash, short hash,
  committer time, author, subject). Categories: staged/unstaged/untracked/conflicted.
- Backend: `build_service::git_status` runs fixed argv in the canonical repo
  cwd with `GIT_TERMINAL_PROMPT=0`, 10 s timeout (poll + kill), 1 MiB output
  cap; spawn-NotFound → `IntegrationUnavailable`. No other git argv exists.
- Schema: none (live read). DTO `GitStatus { repo_id, branch, detached,
  head_short, ahead, behind, upstream, files: GitFileStatus[], commits:
  GitCommit[] }`. Command: `get_git_status(repo_id)` (read-only).
- Tests: pure parser tests (clean tree, staged+unstaged same file, untracked,
  rename pair, conflict codes, detached header, ahead/behind header, log
  records with `|`/unicode in subject/author, empty log); service test against
  a real temp `git init` repo when `git` is available (skip-free: create the
  commits with the same read-only helper? tests may *create* fixture repo via
  git CLI in a temp dir — test-only writes to a fixture are acceptable and
  already the pattern for disk fixtures; if `git` is absent the test asserts
  `IntegrationUnavailable` instead of silently passing).
- Acceptance: headless gates; `tauri:dev`: open this very project repo, panel
  matches `git status` in a terminal.

### F3 VS Code status + open (BLD-3)
- Flow: status card shows `VS Code CLI found at <path>` or `Not found …` with
  install guidance text. **Open in VS Code** on a repo opens its folder;
  per changed file opens the file (line 1 or given line). The button carries
  project (+task when launched from a commit/task context) names in its label;
  after launch a notice shows the return reference ("Opened <repo> for
  <project> — return to the Build tab"). Disabled when not installed.
- Frontend: status card + buttons in `RepositoriesView`/`GitStatusPanel`;
  launches-from-task button in `CommitsView` (F4).
- Pure: `vscode_open_argv` builder (`code -r <folder>`,
  `code -r <folder> -g <file>:<line>:1` — wait, CLI form is
  `code -r --goto <file>:<line>`; builder returns argv after the program),
  `find_code_on_path` is service-side (filesystem), builder is pure.
- Backend: `get_vscode_status` → `{ installed, code_path, checked_paths }`
  (PATH entries + `/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code`
  on macOS); `open_in_vscode(repo_id, relative_path?, line?)` validates the
  relative path stays inside the canonical repo (reuse
  `files::resolve_under_root`), requires the target to exist, spawns detached,
  spawn failure → `IntegrationUnavailable`/`Io`. The static port registry
  (`integrations.rs`, Sidebar) is intentionally unchanged (handoff H1).
- Schema: none. DTOs `VsCodeStatus`, `VsCodeOpenResult { repo_id, target,
  project_name, task_title }` (the return-navigation reference).
  Commands: `get_vscode_status`, `open_in_vscode`.
- Tests: pure argv-builder tests (folder, file, file+line, line clamped ≥1);
  service tests: status shape on this machine (installed may be true/false —
  assert types, not presence), open with uninstalled code → error kind, path
  escaping the repo refused, missing file refused. **Never actually launch VS
  Code in tests** (headless + no machine actions): launch is via an injectable
  spawn closure defaulting to `Command::spawn`; tests inject a recorder.
- Acceptance: headless gates; `tauri:dev` owner check: status card truthful,
  Open launches VS Code on the right folder/file, absent-VS-Code fallback text.

### F4 Commit-to-task links (BLD-5)
- Flow: Commits view → pick repo → recent commits (from F2) and existing links.
  *Suggest* with a user-chosen rule (radio): `task_id_in_subject` (full task id
  or its last 8 chars as `#xxxxxxxx` — corrected during BLD-5: the first 8
  of a UUIDv7 are a shared timestamp prefix), `title_in_subject` (task title,
  case-insensitive), `manual` (no suggestions). Suggestions list commit ↔ task
  with the matched rule; **Link** confirms. Manual: choose commit + task from
  the project's tasks → Link. Unlink = two-step confirm, soft-delete.
- Frontend: `CommitsView.tsx` (rule radio, suggestion list, manual form,
  links list with Open-task buttons via `openArtifact`).
- Pure: `suggest_commit_tasks(commits, tasks, rule) -> Vec<(hash, task_id)>`
  (deduped, order-stable), hash validation.
- Backend: `link_commit_to_task(repo_id, hash, task_id, matched_by)`
  (repo+task live, task in same project as repo → else Validation; live
  duplicate → Conflict), `list_commit_links(repo_id)`, `unlink_commit`
  (soft), `suggest_commit_links(repo_id, rule)` (runs F2 log read internally,
  applies pure matcher over live project tasks).
- Schema: `commit_link` (§6). DTO `CommitLink`. Commands above (3 mutations
  emit; suggest is read-only).
- Tests: pure matcher tests (each rule, `#tag` = last-8, prefix-collision regression, case folding, title
  substring, no-match, dedupe); DB tests (link/list/unlink, duplicate conflict,
  cross-project task refused, unknown task/repo, soft-deleted excluded).
- Acceptance: headless gates; `tauri:dev`: rule suggestions appear for a
  `#<short-id>` commit, link persists across restart, task opens from the list.

### F5 Dev commands (BLD-4)
- Flow: Commands view → create (name, command string, repo, optional working
  subdir inside the repo, timeout) → stored list shows parsed argv preview.
  **Run** opens a consent dialog: exact argv, working directory, timeout;
  Run/Cancel. Backend re-parses, refuses operator tokens, spawns argv directly
  (no shell) in the repo cwd, captures output (256 KiB cap, head kept),
  enforces timeout (poll + kill), records a `dev_command_run` row, returns
  `{ exit_code, timed_out, truncated, output, duration_ms }`. History list per
  command shows runs. Delete command = two-step, soft (runs stay via FK rows
  but are unreachable — acceptable, matches soft-delete pattern elsewhere).
- Frontend: `DevCommandsView.tsx`, consent dialog reuses plain confirm-state
  panel (not the editor dialog), output `<pre>` panel, run history.
- Pure: `parse_dev_command(&str) -> Vec<String>` tokenizer (single/double
  quotes, backslash escapes; refuses unterminated quotes, shell operators as
  standalone tokens or unquoted `; & | > < \`` `$()` `$(` sequences, NUL,
  newlines in tokens, caps) + `validate_working_dir` (relative, resolves
  inside repo).
- Backend: `create_dev_command` (repo live + in project, parse at save),
  `list_dev_commands(project_id)`, `delete_dev_command`,
  `run_dev_command(command_id)` (consent is a frontend gate; backend still
  re-validates everything and is the only execution path), `list_dev_runs`.
  Runner: spawn with piped stdout+stderr merged by two reader threads into a
  capped buffer, poll `try_wait` to deadline, kill on expiry.
- Schema: `dev_command`, `dev_command_run` (§6). DTOs `DevCommand`,
  `DevCommandRun`, `DevCommandResult`. Mutations emit; run emits too (history).
- Tests: pure tokenizer tests (quoting, escapes, every refused operator,
  caps); DB tests (CRUD, save-time refusal writes nothing, cross-project repo
  refused); runner tests with harmless argv (`/bin/echo`, `/bin/false`,
  a `sleep`-argv timeout case using a short timeout override in test only via
  the service's internal runner fn) — tests never run user shell strings.
- Acceptance: headless gates; `tauri:dev`: store `echo`-class harmless command,
  consent dialog shows argv+cwd, run shows output+exit 0, `false` shows exit 1,
  long output truncates with flag, timeout kills and records timed_out.

### F6 Issue/bug tracker (BLD-6)
- Flow: Issues view → create (title, reproduction/details body, severity,
  environment, optional repo, optional task) → list filterable by status
  (segmented buttons incl. All); row shows severity+status badges (text),
  Open-task button when linked; status change via select (open → in_progress
  → resolved → closed, any transition allowed, recorded); delete two-step.
- Frontend: `IssuesView.tsx`. Pure: severity/status labels, validation mirror.
- Backend: `create_build_issue`, `list_build_issues(project_id, status?)`,
  `set_build_issue_status`, `delete_build_issue`. Scope checks mirror
  `reporting::require_project_task` (task must be live + same project; repo
  must be live + same project).
- Schema: `build_issue`. DTO `BuildIssue`. Commands emit on mutation.
- Tests: pure enum/label tests; DB tests (CRUD, scope refusals write nothing,
  status transitions, soft-delete exclusion, repo/task nulls).
- Acceptance: gates; `tauri:dev` create an issue with repro steps, link a
  task, move status, restart, still there.

### F7 Release tracker (BLD-7)
- Flow: Releases view → create (version e.g. `1.2.0`, optional repo, notes =
  changes, known issues) → detail row with release checks editor (add check
  text, toggle done) → status segmented control planned/released/archived;
  setting `released` stamps `released_at` once (clearing status back to
  planned clears it — documented behaviour), delete two-step.
- Frontend: `ReleasesView.tsx`. Pure: checks JSON parse/serialize
  (`[{label, done}]`, ≤ 50 checks, label ≤ 200), version label validation
  (non-empty ≤ 64), status labels.
- Backend: `create_build_release`, `list_build_releases`,
  `update_build_release` (status + checks only — keep surface small),
  `delete_build_release`.
- Schema: `build_release` with `checks_json TEXT DEFAULT '[]'`. DTO `BuildRelease`.
- Tests: pure checks round-trip/refusals; DB tests (create/list, status +
  released_at stamp/clear, checks persist, scope refusals, soft-delete).
- Acceptance: gates; `tauri:dev` create release, tick checks, mark released,
  restart persists.

### F8 Snippets + environment notes (BLD-8)
- Flow: Snippets view → create (title, language, code, source ref e.g.
  `src/main.rs:42`, optional repo) → filter box matches title/language/code
  (pure TS filter); env-notes section → create (title, body, optional repo)
  → list per project/repo. Delete two-step (row only).
- Frontend: `SnippetsView.tsx` (both sections). Pure: filter + validation.
- Backend: `create_build_snippet`, `list_build_snippets`,
  `delete_build_snippet`, `create_env_note`, `list_env_notes`,
  `delete_env_note`.
- Schema: `build_snippet`, `build_env_note`. DTOs `BuildSnippet`, `EnvNote`.
- Tests: pure filter tests; DB tests (CRUD, scope, caps, soft-delete).
- Acceptance: gates; `tauri:dev` add snippet + env note, filter finds snippet.

### F9 Studio shell + usage docs (BLD-9, woven through BLD-3…8)
- `src/studios/build/index.tsx`: view toggle (Repositories, Dev Commands,
  Commits, Issues, Releases, Snippets) reusing the Plan studio toggle pattern
  (`.studio__view-toggle` classes already in shell.css); no-project placeholder;
  each view fetches its own data and subscribes to `workspace-changed`.
- `build.css`: token-only styles for all Build views (shell.css frozen).
- `docs/BUILD-USAGE.md`: user guide updated each slice (create in BLD-3).
- Final slice: audit pass over Build-owned files only, fix, re-run all gates.

## 4. Backend shape (verified against the repo)

- Commands already present to mirror: `create_container` etc. (`commands/mod.rs`
  ~L1047+), `get_time_report` pattern (`reporting.rs` service + thin command),
  `emit_changed` after mutations, `DbState::with_conn`.
- Reuse, do not duplicate: `files::resolve_under_root` (repo confinement),
  `files::validate_project_root` (only for project-root checks), domain
  `new_id()`/`now_ms()` from `core/domain.rs`, repository scope-check style of
  `reporting.rs::require_project`/`require_project_task`, soft-delete +
  revision-bump SQL pattern of `soft_delete_saved_view`, graph untouched.
- New files: `src-tauri/src/core/build.rs` (pure),
  `src-tauri/src/core/build_service.rs` (service + subprocess runners),
  `src-tauri/migrations/0009_build_studio.sql`,
  `src-tauri/tests/build.rs` (pure), `src-tauri/tests/build_service.rs` (DB/disk/runner),
  `src/studios/build/{build-format.ts,.test.ts,build.css,RepositoriesView.tsx,
  GitStatusPanel.tsx,DevCommandsView.tsx,CommitsView.tsx,IssuesView.tsx,
  ReleasesView.tsx,SnippetsView.tsx,index.tsx}`.
- Shared appends ONLY (re-read each file immediately before editing; another
  session is live in this tree): `core/mod.rs` (+2 `pub mod` lines),
  `core/persistence.rs` (migration include + `LATEST_SCHEMA_VERSION` 8→9 — if a
  parallel slice lands 0009 first, renumber Build's file to the next number
  and record it in progress), `core/repositories.rs` (appended Build section),
  `commands/mod.rs` (appended Build command section + import names),
  `lib.rs` (handler entries appended), `core-api/types.ts` (DTOs appended).
- `integrations.rs` static port registry and all shell/workspace/design files:
  **not edited** (handoffs §9).

## 5. DTOs (wire, snake_case as existing)

`BuildRepo`, `GitStatus{repo_id, branch: string|null, detached, head_short:
string|null, upstream: string|null, ahead, behind, files: GitFileStatus[],
commits: GitCommit[]}`, `GitFileStatus{path, orig_path: string|null, x, y,
category: 'staged'|'unstaged'|'untracked'|'conflicted'}`,
`GitCommit{hash, short_hash, committed_at, author, subject}`,
`VsCodeStatus{installed, code_path: string|null}`, `VsCodeOpenResult{repo_id,
target, project_name, task_title: string|null}`,
`DevCommand`, `DevCommandRun`, `DevCommandResult{run_id, exit_code:
number|null, timed_out, truncated, output, duration_ms}`,
`CommitLink`, `CommitSuggestion{commit: GitCommit, task_id, task_title,
matched_by}`, `BuildIssue`, `BuildRelease` (+`checks: ReleaseCheck[]`
parsed from `checks_json` at the DTO layer — Rust serializes parsed checks,
never raw JSON, TS mirrors), `BuildSnippet`, `EnvNote`.
Exact Rust field names are fixed at BLD-2 and mirrored 1:1 in `types.ts`.

## 6. Data model and file formats

**No new file format.** All Build data lives in the existing SQLCipher DB;
authored content of repos stays in the user's repo folders untouched.
Owner-approval gate for schema: **granted 2026-12-30** (question above) for
exactly migration 0009 below; forward-only, safety-copy machinery in
`persistence.rs` unchanged, no existing migration edited.

`0009_build_studio.sql` (all ids TEXT PK UUIDv7, unix-ms timestamps,
`deleted_at` soft delete where noted, `revision`):

```sql
build_repo      (id, project_id FK project, name, path,
                 created_at, updated_at, deleted_at, revision)
dev_command     (id, project_id FK, repo_id FK build_repo, name, command,
                 working_dir DEFAULT '', timeout_seconds DEFAULT 120,
                 created_at, updated_at, deleted_at, revision)
dev_command_run (id, command_id FK dev_command, started_at, finished_at,
                 exit_code NULL, timed_out DEFAULT 0, truncated DEFAULT 0,
                 output DEFAULT '', created_at, revision)
commit_link     (id, repo_id FK, task_id FK task, commit_hash, subject DEFAULT '',
                 matched_by CHECK(manual|task_id_in_subject|title_in_subject),
                 created_at, updated_at, deleted_at, revision)
build_issue     (id, project_id FK, repo_id FK NULL, task_id FK NULL, title,
                 body DEFAULT '', severity CHECK(low|medium|high|critical),
                 status CHECK(open|in_progress|resolved|closed),
                 environment DEFAULT '', created_at, updated_at, deleted_at, revision)
build_release   (id, project_id FK, repo_id FK NULL, version,
                 status CHECK(planned|released|archived), notes DEFAULT '',
                 known_issues DEFAULT '', checks_json DEFAULT '[]',
                 released_at NULL, created_at, updated_at, deleted_at, revision)
build_snippet   (id, project_id FK, repo_id FK NULL, title, language DEFAULT '',
                 code, source_ref DEFAULT '',
                 created_at, updated_at, deleted_at, revision)
build_env_note  (id, project_id FK, repo_id FK NULL, title, body DEFAULT '',
                 created_at, updated_at, deleted_at, revision)
+ indexes on project_id / repo_id / command_id / task_id.
```

Before/after sample: a v8 DB (projects/tasks/containers only) opens after
migration with identical rows plus seven empty Build tables; `user_version`
8 → 9; a `*.safety-*.db` copy is taken first (existing machinery). Migration
test mirrors `migration_from_v7_…` in `tests/persistence.rs`.

## 7. Slices in build order (four gates each)

Gates from `NgWorkbench/`: `(cd src-tauri && cargo test)`,
`(cd src-tauri && cargo check --all-targets)`, `npx vitest run`,
`npm run build`. A gate failure in a parallel session's files is recorded as
such (with the failing file named), never "fixed" by weakening tests or
editing their files; Build slices wait for a compiling tree where possible.

| Slice | Content | Checkpoint in progress file |
|---|---|---|
| BLD-1 | Pure Rust `core/build.rs` + `tests/build.rs`; pure TS `build-format.ts` + test. No schema/commands/UI. | counts |
| BLD-2 | Migration 0009 + repository section + persistence bump + migration test; DTOs in `types.ts`. | counts |
| BLD-3 | Repo CRUD + git status + VS Code status/open (service+commands); stub-free minimal studio shell (`index.tsx` + Repositories/Git views + `build.css`) + `docs/BUILD-USAGE.md` skeleton. | counts |
| BLD-4 | Dev commands CRUD + consent-run + history + `DevCommandsView`. | counts |
| BLD-5 | Commit links + suggestions + `CommitsView`. | counts |
| BLD-6 | Issues + `IssuesView`. | counts |
| BLD-7 | Releases + checks + `ReleasesView`. | counts |
| BLD-8 | Snippets + env notes + `SnippetsView`. | counts |
| BLD-9 | Final pass: usage docs complete, own-code audit, full gates, final report. | counts |

## 8. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Parallel session edits shared files mid-slice (observed live: Research `core/research.rs` appeared during planning) | Build-owned files for everything new; shared files append-only, re-read immediately before each edit; migration number re-checked against `persistence.rs` at BLD-2; gate failures in their files reported, not repaired. |
| Migration number collision (editors plan reserved 0009–0012; Research may script its own) | Owner chose Build = next free number at implementation time; handoff H5 tells editors/Research sessions to renumber theirs after Build's. |
| Dev-command execution harm | argv-only (no shell), operator tokens refused, consent dialog every run, cwd confined to canonical repo, timeout kill, output caps, run history. Stored command is the user's own, in their repo. |
| `git`/`code` absent or odd versions on macOS 13 | Porcelain v1 `-z` (stable for years); spawn failure → `IntegrationUnavailable` with guidance; parsers are pure and unit-tested with recorded-style fixtures. |
| Subprocess hangs / floods | 10 s git timeout, dev-command timeout, reader-thread capture with hard caps, kill on expiry. |
| Repo outside project root bypasses files-service confinement | Canonicalize repo path; `.git` required; file targets only via `resolve_under_root(canonical_repo)`; cwd is the canonical repo. Linking never writes to the repo (git read-only argv; `GIT_TERMINAL_PROMPT=0`). |
| Headless session cannot verify launches/UI | Injectable spawner in tests (no real `code` launch in tests); every slice lists exact `tauri:dev` owner checks; nothing visual is claimed. |

## 9. Handoffs for shell/shared files (recorded, NOT edited here)

- **H1 Sidebar port status:** `integrations.rs` still reports VS Code
  `disconnected` statically. Future: make `list_integration_ports` reflect
  `get_vscode_status` detection (touches core + possibly Sidebar).
- **H2 Command palette:** no repo/issue quick-open entries. Future: add Build
  entries in `CommandPalette.tsx` (parallel session owns it now).
- **H3 Tabs/Inspector:** `build_repo`/`build_issue` are not tab entity types.
  Future tab support needs `workspace.rs::tab_target_active`,
  `ArtifactSurface`, `Inspector`, `open_artifact_in_new_window` project
  resolution in `commands/mod.rs`, and session sanitize tests.
- **H4 CSS:** Build styles are in `studios/build/build.css` (token-only) while
  `shell.css` is frozen; fold into `shell.css` when unfreezed if desired.
- **H5 Migration numbering:** editors E3/E8/E9/E10 (`0009_container_activity`
  etc. in `docs/editors-upgrade-plan.md`) and any Research migration must be
  numbered **after** `0009_build_studio.sql`. Do not edit applied migrations;
  renumber only the not-yet-created files/plans.
- **H6 Search:** Build entities are not in FTS5 (`core/search.rs`,
  `rebuild_search_index`) yet; snippets/issues can be indexed later.

## 10. Open questions (all answered 2026-12-30 — recorded above)

Owner answers: coordinated-window VS Code via `code` CLI; in-app dev-command
runs with per-run consent; any absolute repo path allowed; read-only `git`
subprocess; Build gets the next migration number with editors renumbering
after it. Remaining product choices made here as documented defaults (easy to
change, no format impact): dev-command timeout 120 s; commit-suggestion rules
are exactly `task_id_in_subject` / `title_in_subject` / `manual`; release
status changes stamp/clear `released_at`; snippet search is in-UI filtering,
not FTS.
