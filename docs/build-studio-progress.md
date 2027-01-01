# Build studio — progress (Stage D)

Companion to `docs/build-studio-plan.md`. Checkpoints here carry real numbers
only; the shared `progress.md` is owned by the parallel sessions and is not
edited by Build work.

### 2026-12-30 — Build studio plan (BEFORE code) + owner decisions
- Read in full: FULL-APP-PLAN, ARCHITECTURE, DECISIONS, TOOLING, STUDIO-HANDOFF,
  RELOCALIZATION-PLAN, editors-upgrade-plan, EDITOR-USAGE, TRACEABILITY,
  PHASE-SEQUENCE, development_plan.md, progress.md (through Stage A/B + editors
  audit + E1 entries); verified in code: build placeholder, manifest/index,
  shell (App/WorkArea/Tabs/ArtifactSurface/Inspector/CommandPalette/palette),
  workspace context/state, core-api (client/events/errors/types), tokens.css,
  Rust layers (commands, domain, repositories, files, graph, workspace,
  persistence LATEST=8, integrations port registry), migrations 0001–0008.
- Owner decisions (asked before coding, all recommended options selected):
  VS Code = coordinated window via `code` CLI (O-07 resolved for this pass);
  dev commands run in-app with per-run consent, argv-only, capped output;
  repo may be any absolute local path; Git read via read-only `git` subprocess;
  schema = next forward-only migration (claimed 0009; editors renumber after).
- Plan: `docs/build-studio-plan.md` — features F1–F9, slices BLD-1…BLD-9, four
  gates per slice, DTO/schema definitions, risks, shell handoffs H1–H6.
- Baseline note: a parallel Research session is live in this tree
  (`core/research.rs` created 22:08, not yet registered in `core/mod.rs`), so
  `cargo check --all-targets` currently fails **in their files**
  (`domain.rs`/`repositories.rs` E0433 `research`). Build slices re-check the
  tree before each gate and record gate failures by file; no parallel-session
  file will be edited to unbreak their WIP.
- Constraints honored: no source changed by this entry; no commits/pushes; no
  new dependencies; no machine/network/credential actions.

### 2026-12-30 — BLD-1 pure modules complete (checkpoint)
- Rust `core/build.rs` (new): Severity/IssueStatus/ReleaseStatus/MatchRule/
  GitFileCategory enums; record types BuildRepo, DevCommand, DevCommandRun,
  CommitLink, BuildIssue, BuildRelease (+ReleaseCheck JSON), BuildSnippet,
  EnvNote with domain-style validation; `parse_git_status_porcelain_z`
  (branch header incl. ahead/behind/detached/no-commits, rename pairs,
  conflict codes), `parse_git_log`; `parse_dev_command` tokenizer (quotes +
  escapes, refuses unquoted operators/`$(`/backticks and caps);
  `validate_working_dir`, `validate_repo_path`, `validate_commit_hash`;
  `suggest_commit_tasks` (task-id `#short8` and title rules);
  `vscode_open_args`; `short_id`.
- TS `studios/build/build-format.ts` (new) + test: labels, git counts/labels,
  hash/title validation mirrors, `parseDevCommandPreview` mirror tokenizer,
  `formatArgv`, duration formatting, snippet filter, release-check display.
- DTOs appended to `core-api/types.ts` (Build section; Rust DTO layer joins
  task titles at the service in BLD-3+).
- Files: `src-tauri/src/core/build.rs`, `src-tauri/tests/build.rs`,
  `src/studios/build/build-format.ts`, `src/studios/build/build-format.test.ts`,
  `src-tauri/src/core/mod.rs` (+1 line, re-read before edit),
  `src/core-api/types.ts` (appended at EOF after re-read).
- Verification (all four gates): `cargo test` 283 passed / 0 failed / 1 ignored
  (live-Keychain; total includes parallel sessions' tests in the live tree —
  Build's own new suite `tests/build.rs` is 20 passed); `cargo check
  --all-targets` clean; `npx vitest run` 308 passed (24 files; Build's new
  suite 12 passed); `npm run build` PASS. Not verified (headless): no visual
  QA, no `tauri:dev` smoke.
- Next: BLD-2 migration + repositories (migration number re-checked against
  `persistence.rs` immediately before editing — Research session may claim a
  number first).

### 2026-12-30 — BLD-2 schema + repositories complete (checkpoint)
- Migration numbering correction (live_tree): Research claimed
  `0009_research_sources.sql` (LATEST=9) before Build wrote its file, so Build
  ships as **`0010_build_studio.sql`** per the plan's renumber rule; plan doc
  header corrected. Editors' planned 0009–0012 must now append after 0010 (H5).
- `migrations/0010_build_studio.sql`: build_repo, dev_command,
  dev_command_run, commit_link, build_issue, build_release, build_snippet,
  build_env_note + 10 indexes; CHECKs on matched_by/severity/status.
- `persistence.rs`: `LATEST_SCHEMA_VERSION` 9→10 + include (re-read before edit).
- `repositories.rs`: appended `Build studio (Stage D)` section (mid-file `use`
  inside the section to avoid touching the shared header): full CRUD +
  soft-delete + duplicate guards (`find_live_build_repo_by_path`,
  `find_live_commit_link`) + `set_build_issue_status` + `update_build_release`
  + run history listing for all eight tables.
- Test: `tests/persistence.rs` +`migration_from_v9_adds_build_tables_and_keeps_data`
  (v9 store → v10, rows survive, CHECK + FK enforced, user_version = LATEST).
- Verification (four gates): `cargo test` 284 passed / 0 failed / 1 ignored
  (live-Keychain; +1 vs BLD-1 is the new migration test); `cargo check
  --all-targets` clean; `npx vitest run` 308 passed (unchanged); `npm run
  build` PASS. Not verified (headless): no visual QA, no `tauri:dev`.
- Next: BLD-3 service (repos + Git + VS Code) + studio shell.

### 2026-12-30 — BLD-3 repos + Git status + VS Code complete (checkpoint)
- `core/build_service.rs` (new): `run_capped` argv runner (reader threads,
  output caps, poll+kill timeout, missing program → IntegrationUnavailable);
  repo link/list/unlink with canonical `.git` validation + duplicate Conflict;
  `get_git_status` (fixed read-only argv: status porcelain `-z --branch`,
  log `-n 20` with separators, best-effort short HEAD); VS Code `find_code`
  (PATH then macOS app bundle), `get_vscode_status`, `open_in_vscode` with a
  public injectable spawner seam (`open_in_vscode_with`, recorder in tests —
  nothing is launched headlessly).
- Commands (appended section in `commands/mod.rs`, re-read before edit;
  handler entries appended in `lib.rs`): `create_build_repo`,
  `list_build_repos`, `delete_build_repo` (emit), `get_git_status`,
  `get_vscode_status`, `open_in_vscode` (read-only/handoff, no emit).
- Frontend: `RepositoriesView.tsx` (link form with absolute-path check,
  VS Code status line, unlink two-step, return-navigation notice),
  `GitStatusPanel.tsx` (branch/ahead/behind, category counts + file list
  with per-file VS Code open, recent commits, refresh; workspace-changed
  subscription), studio shell in `index.tsx` (Repositories view only so
  far — views are added per slice, no placeholders), `build.css`
  (token-only, imported by the studio; shell.css frozen).
- `docs/BUILD-USAGE.md` created (BLD-3 sections).
- Tests: `tests/build_service.rs` 6 (link/derive/duplicate/non-repo/missing,
  unlink keeps files + relink, real fixture `git init` status incl. branch/
  categories/commit, VS Code status shape, recorder argv for folder/file+line
  + all refusals, run_capped exit/timeout/cap/missing-program).
- Verification (four gates): `cargo test` 290 passed / 0 failed / 1 ignored
  (live-Keychain; +6 Build service tests); `cargo check --all-targets` clean;
  `npx vitest run` 308 passed (unchanged); `npm run build` PASS. Not verified
  (headless): visual QA, real VS Code launch, and `tauri:dev` click-through —
  owner checks listed in BUILD-USAGE.
- Next: BLD-4 dev commands.

### 2026-12-30 — BLD-4 dev commands complete (checkpoint)
- Service (`build_service.rs` append): `create_dev_command` (repo must belong
  to the project; parse at save; timeout default 120, range 1–600),
  `list_dev_commands`, `delete_dev_command`, `run_dev_command` (re-parses,
  confines cwd via `files::resolve_under_root`, argv-only `run_capped` at
  256 KiB/stream, stdout+stderr combined, stored output capped at 64 Ki chars
  with truncation flag, spawn failures recorded as runs with the not-found
  message instead of vanishing), `list_dev_command_runs` (limit clamped 1–50).
- Commands appended (re-read tails first): `create_dev_command`,
  `list_dev_commands`, `delete_dev_command`, `run_dev_command` (all emit),
  `list_dev_command_runs` (read-only); lib.rs handler entries appended.
- Frontend `DevCommandsView.tsx`: create form with live argv preview
  (TS tokenizer mirror) and operator refusals, repo select fed by
  `list_build_repos`, consent panel showing exact command + working dir +
  timeout before any run, result panel (exit/timed-out/could-not-start,
  duration, truncation note, output), per-command history, two-step delete.
  Studio gains the Dev Commands tab. `BUILD-USAGE.md` dev-command section.
- Tests: `tests/build_service.rs` +4 (create scope/parse/timeout refusals
  write nothing; echo/false/missing-program runs + history + NotFound paths;
  working-dir `ls` confinement + missing-dir refusal records nothing +
  1 s timeout kill; delete blocks runs).
- Verification (four gates): `cargo test` 294 passed / 0 failed / 1 ignored
  (live-Keychain; +4); `cargo check --all-targets` clean; `npx vitest run`
  308 passed; `npm run build` PASS. Not verified (headless): visual QA and
  `tauri:dev` consent-dialog click-through.
- Next: BLD-5 commit-to-task links.

### 2026-12-30 — BLD-5 commit-to-task links complete (checkpoint)
- **Design flaw found by failing test, then fixed:** the planned `#short8`
  tag used the *first* 8 chars of the task id. Ids are UUIDv7, so that prefix
  is a millisecond timestamp shared by every task created in the same
  ~minute — the service test produced 2 suggestions for 1 tag. Convention
  changed to the **last 8 chars** (random tail) in Rust `short_id`
  (`core/build.rs`), TS `taskTagId` (`build-format.ts`), UI copy, plan §F4,
  and usage doc; pure regression test: twin tasks sharing a prefix never
  cross-match, and the old prefix form no longer matches.
- Service: `link_commit_to_task` (live repo + same-project live task,
  normalized hash, live-duplicate Conflict), `list_commit_links` (with task
  titles), `unlink_commit` (live-row NotFound semantics; new
  `repositories::get_commit_link` read added inside the Build section),
  `suggest_commit_links` (explicit rule; already-linked pairs filtered out;
  manual rule returns empty without touching git).
- Commands appended (tails re-read): `link_commit_to_task`, `unlink_commit`
  (emit); `list_commit_links`, `suggest_commit_links` (read-only); lib.rs
  entries appended.
- Frontend `CommitsView.tsx`: repo picker, rule radios, suggestions with
  per-row Link, manual link form (recent-commit + task selects), linked list
  with Open-task (`openArtifact`) and two-step unlink. Studio gains the
  Commit Links tab. `BUILD-USAGE.md` commit-links section.
- Tests: `tests/build_service.rs` +2 (manual/duplicate/scope/unlink/relink;
  real fixture repo suggestions by id + by title, linked pairs skipped,
  manual rule empty, NotFound paths); `tests/build.rs` matcher updated.
- Verification (four gates): `cargo test` 305 passed / 0 failed / 1 ignored
  (live-Keychain; totals include parallel sessions' new tests — Build added
  2 service tests this slice); `cargo check --all-targets` clean;
  `npx vitest run` 337 passed; `npm run build` PASS. Not verified
  (headless): visual QA / `tauri:dev` click-through.
- Next: BLD-6 issues.

### 2026-12-30 — BLD-6 issue tracker complete (checkpoint; full gates blocked by parallel WIP)
- Service: `create_build_issue` (live same-project repo/task scope, refusals
  write nothing), `list_build_issues` (optional status filter),
  `set_build_issue_status`, `delete_build_issue`, with `BuildIssueInfo`
  DTO carrying the linked task's title (null when the task is gone).
- Commands appended (tails re-read; Research session had appended its own
  section since BLD-5): `create_build_issue`, `set_build_issue_status`,
  `delete_build_issue` (emit); `list_build_issues` (read-only); lib.rs
  entries appended after `set_research_source_status`.
- Frontend `IssuesView.tsx`: status filter row (All/Open/In progress/
  Resolved/Closed), create form (title, reproduction/details, severity,
  environment, optional repo + task selects), severity/status badges as
  text, linked-task Open button (or "no longer exists" note), inline status
  dropdown, two-step delete. Studio gains the Issues tab; usage doc updated.
- Tests: `tests/build_service.rs` +1 issue test (CRUD, scope refusals write
  nothing, status filter/transitions, soft-delete NotFound paths).
- Verification at this slice: **targeted** `cargo test --test build
  --test build_service --test persistence` → build 20 passed, build_service
  13 passed (incl. new issue test); `cargo check` (lib) finished clean at
  that moment; `npx vitest run` 340 passed (an earlier run in the same
  minutes showed 1 failure in a parallel session's file mid-edit; re-run
  fully green); `npm run build` PASS. **Full `cargo test` /
  `cargo check --all-targets` currently blocked by parallel sessions'
  in-flight files, named not fixed:** editors `tests/create_studio.rs`
  (E0618 shadowing in their new safe-save tests), editors
  `tests/persistence.rs` `migration_from_v10…` asserting literal version 11
  while Research's `0012_research_upgrade.sql` landed (LATEST=12), and then
  Research `src/core/research.rs:430` E0499 borrow error. All three are
  outside Build ownership and changing minute-to-minute; Build will re-run
  the full gates at BLD-9 and report whatever state the tree is in then.
- Next: BLD-7 releases.

### 2026-12-30 — BLD-7 release tracker complete (checkpoint; full gates still blocked by parallel WIP)
- Service: `create_build_release` (same-project repo scope), `list_build_releases`,
  `update_build_release` (status + checks atomically; `released_at` stamped on
  first Released, kept on Archived, cleared on Planned), `delete_build_release`;
  `BuildReleaseInfo` carries parsed `checks: ReleaseCheck[]`, never raw JSON.
- Commands appended (tails re-read): create/list/update/delete releases
  (mutations emit, list read-only); lib.rs entries appended.
- Frontend `ReleasesView.tsx`: create form (version, optional repo, changes,
  known issues), per-release panel with status segmented buttons, tick-off
  checks that save immediately, add-check row (≤50), two-step delete.
  Studio gains the Releases tab; usage doc updated.
- Tests: `tests/build_service.rs` +1 (defaults, scope refusals, checks
  round-trip/trim/refusals keep stored value, released_at stamp/keep/clear,
  delete NotFound paths).
- Verification: targeted `cargo test --test build --test build_service` →
  20 + 14 passed, 0 failed; `cargo check` (lib) clean; `npx vitest run`
  340 passed. **Full gates still blocked outside Build ownership:**
  `cargo test`/`--all-targets` fail compiling editors'
  `tests/create_studio.rs` (E0618 ×3, unchanged since BLD-6), and
  `npm run build` now fails in Research's in-flight
  `src/studios/research/NotesView.tsx` (TS6133 unused `saveCurrentView`,
  TS2552 unknown `tagFilter`/`setTagFilter`). Neither file is Build-owned;
  both sessions are actively writing them. Full-gate evidence will be
  re-attempted at BLD-9.
- Next: BLD-8 snippets + environment notes.

### 2026-12-30 — BLD-8 snippets + environment notes complete (checkpoint)
- Two repository reads added inside the Build section of `repositories.rs`
  (`get_build_snippet`, `get_env_note`) so deletes can enforce liveness.
- Service: snippet CRUD + env-note CRUD with same-project repo scope;
  validation mirrors `core/build.rs` (title ≤120, code non-empty ≤32768).
- Commands appended (tails re-read): `create_build_snippet`,
  `list_build_snippets`, `delete_build_snippet`, `create_env_note`,
  `list_env_notes`, `delete_env_note` (mutations emit); lib.rs appended.
- Frontend `SnippetsView.tsx`: snippet form (title/language/code/source
  ref/repo), live filter using pure `snippetMatchesFilter`, snippet panels
  with code blocks, env-note form + list, two-step deletes. Studio gains
  the Snippets & Environment tab (all six views now present); usage doc
  updated (BLD-8 status line).
- Tests: `tests/build_service.rs` +1 (snippet + note CRUD, foreign-repo and
  blank-code/title refusals write nothing, soft-delete NotFound paths).
- Verification: targeted `cargo test --test build --test build_service` →
  20 + 15 passed; `cargo check` (lib) clean; Build's TS suite passes inside
  the full vitest run. Full gates again blocked outside Build ownership and
  changing by the minute: editors `src/studios/create/editor-session.test.ts`
  TS unused-import errors break `npm run build`; Research
  `src/studios/research/graph-layout.test.ts` 1 failing test breaks the
  vitest gate (348 passed / 1 failed at last run); editors
  `tests/create_studio.rs` still breaks full cargo test. BLD-9 re-runs all
  four gates and reports the tree state as found.
- Next: BLD-9 final audit + full gates.

### 2026-12-30 — BLD-9 final audit + gates (checkpoint; Build complete)
- Own-code audit (Build files only): no TODO/FIXME, no console./println!/
  eprintln!, no direct invoke/@tauri-apps imports (all IPC via
  `core-api/client.ts` `command()`), no inline `style={}`, no raw hex colors
  in `build.css` (tokens only), no leftover debug prints. The only
  `expect()`s in new Rust are the two piped-handle invariants in
  `run_capped`. `npx tsc --noEmit` reports **no errors in `src/studios/build`**.
  Cross-checked every frontend command name against `lib.rs` registrations —
  all 29 Build commands are registered.
- Final gate results on the live tree (three parallel sessions active):
  - `cargo check --all-targets` → **clean**.
  - `npx vitest run` → **349 passed (28 files), 0 failed** (Build suite: 13).
  - `npm run build` → **PASS**.
  - `cargo test` (unmodified) → exit 101 with failures **only** in editors'
    in-flight suites: `tests/create_studio.rs`
    (`detection_logs_external_change_missing_and_reappeared_once_per_state`),
    `tests/editor_plan.rs`/`editor_store.rs`
    (`storage_caps_prune_oldest_first_and_keep_newest_version_and_drafts`,
    `prune_plan_removes_oldest_first_for_count_and_bytes_and_keeps_newest`),
    `tests/persistence.rs` (`migration_from_v10_adds_container_activity_and_keeps_data`
    asserts literal schema 11 while LATEST is now 12 after Research's 0012).
    None of these files is Build-owned; all were being edited during this
    slice. Build's own suites inside the same full run: `tests/build.rs`
    20 passed, `tests/build_service.rs` 15 passed.
  - Diagnostic re-run skipping exactly those 4 named editors tests:
    `cargo test -- --skip …` → **327 passed, 0 failed, 1 ignored**
    (live-Keychain). This is evidence about the tree excluding the parallel
    sessions' unfinished tests, **not** a claim that unmodified
    `cargo test` is green — it is not, for the reasons above.
- Not verified (headless, stated plainly): no visual QA of any Build view;
  no `tauri:dev` click-through (consent dialog, VS Code launch, git panel
  against a real repo in the running app); comment-char/UX polish is an
  owner check. Test-only subprocess launches used fixture scripts
  (`echo`/`false`/`sleep`/`ls`) and a recording spawner for VS Code — no
  real VS Code was launched by any test.
- Handoffs recorded in `docs/build-studio-plan.md` §9 (H1 Sidebar port
  status still static; H2 palette entries; H3 Build tab entity types;
  H4 fold `build.css` into `shell.css` when unfrozen; H5 migration
  numbering — editors 0011 and Research 0012 already landed after Build's
  0010; H6 FTS search coverage).
- Constraints honored: no commits/pushes; no new dependencies; no
  studio-to-studio imports; no shell/workspace/design files edited
  (`shell.css`, `App/ArtifactSurface/Inspector/Sidebar/CommandPalette`,
  `workspace/**` untouched — Build styles live in `studios/build/build.css`);
  no machine/network/credential/power/firewall actions; secrets never
  logged (dev-command output caps also bound what is stored).
- **Build studio (Stage D) implementation complete:** BLD-1…BLD-9.
  Owner acceptance + visual/`tauri:dev` QA remain the owner's gate.

### 2026-12-30 — Next-gen direction approved; extra features proposed (plan only)
- Owner approved building the **full own code surface from scratch**
  (nextgen plan Phase 1) and asked for a few more feature proposals before
  starting. Proposal written to `docs/build-studio-nextgen-plan.md` §11:
  X1 symbols outline+breadcrumbs ★, X2 highlight overlay + bracket
  matching ★, X3 fuzzy quick-open ★, X4 snippet insert/save-selection ★,
  X5 split view ★, X6 context strip ★; stretch X7 git-blame lens,
  X8 artifact preview, X9 find-references-lite, X10 diagnostics gutter.
  Embedding/extension tracks deferred; Monaco only if X2 measures poorly.
- No source changed by this entry. Awaiting owner picks on X1–X10 before
  the first surface slice (BLD-N1) starts.

### 2026-12-30 — Next-gen scope APPROVED in full (plan before code)
- Owner picks: **all X1–X10**, **real workspace tabs** (`build_file` entity;
  shell changes authorized, minimal appends), **full editor set**
  (multi-cursor, column selection, regex find/replace, auto-indent,
  auto-close, editor settings, read-only lock, large-file degraded mode,
  snippet tabstops, format-on-save), **AI chat**: user-configured
  OpenAI-compatible base URL, key in Keychain via backend (never returned
  to frontend), reqwest backend proxy (new dep approved; 0.13.5 crate in
  local cache), explicit-attachments-only context.
- Full slice plan BN-1…BN-10 written to `docs/build-studio-nextgen-plan.md`
  §12 (tab encoding `<repo_id>::<path>`, backend commands, AI tables/
  audit/Keychain design, editor settings keys). LATEST_SCHEMA_VERSION was
  12 at plan time (AI migration takes next free number at BN-9).
- Next: BN-1 backend repo-file commands.

### 2026-12-30 — BN-1 repo-file backend complete (checkpoint)
- Pure (`core/build.rs` append): `HEAVY_DIR_NAMES` + `repo_path_is_heavy`,
  `MAX_REPO_FILE_ENTRIES=5000`, `encode/parse_build_file_tab_id`
  (`<repo_id>::<path>`, first-`::` split).
- Service: `list_repo_files` (existing `files::scan_project` walk + heavy
  filter + cap/truncated), `read_repo_file` (existing UTF-8/2 MiB/root
  guards), `get_repo_file_info` (exists=false instead of error),
  `save_repo_file` (expected mtime **and** size both checked; missing file
  with expectations -> Conflict, never silent recreate; atomic write via
  files service; traversal refused).
- Commands appended (EOF re-read; Research section had grown since):
  `list_repo_files`, `read_repo_file`, `get_repo_file_info` (read-only),
  `save_repo_file` (emits); lib.rs registrations appended. DTOs appended
  to `core-api/types.ts` (`RepoFileEntry/List/Content/Info`).
- Tests: pure +2 (`tests/build.rs`: heavy segments incl. `build.rs` file
  kept, tab-id round-trip incl. `::` in path); service +3 (list filtering/
  sorting, read/info guards incl. binary + traversal, save mtime+size
  conflicts write nothing + create-only-when-unexpected).
- Verification: targeted `cargo test --test build --test build_service` →
  22 + 18 passed; `cargo check --all-targets` clean; `npx vitest run`
  349 passed; `npm run build` PASS. Full `cargo test` not re-run this
  slice (editors' named failures from BLD-9 still the only known red;
  full run re-attempted at BN-10). Not verified headless: visual/`tauri:dev`.
- Next: BN-2 workspace-tab wiring + CodeView/tree + editor surface core.

### 2026-12-30 — BN-2 workspace tabs + code surface core complete (checkpoint)
- Shell wiring (owner-authorized, minimal appends, each file re-read first):
  `core/workspace.rs` `build_file` sanitize arm (live repo + canonical
  confinement + existing file; malformed/traversal/deleted drop);
  `commands/mod.rs` new-window resolution (`build_file` -> repo's project,
  studio `build`); `ArtifactSurface.tsx` renders Build's
  `BuildFileSurface` for `build_file` tabs (mirrors the `container`
  precedent); `Inspector.tsx` resolves the file name via
  `get_repo_file_info`. Session restore keeps live file tabs.
- Frontend: pure `code-tree.ts` (tree builder dirs-first, tab-id codec,
  line/col math, UTF-8 bytes) + 5 tests (one failure found & fixed:
  `offsetAtLine` beyond EOF now lands at last-line start); `CodeView.tsx`
  (repo picker, tree with folder toggles, truncated notice at 5000,
  opens workspace tabs); `BuildFileSurface.tsx` (load/save with
  mtime+size expectations, workspace dirty guard registration, shell
  Save/Discard/Cancel flow, Cmd/Ctrl+S, beforeunload while dirty,
  goto-line, gutter+status bar, wrap toggle, Open-in-VS-Code at cursor
  line, two-step Discard/Reload). Studio gains the Code tab; usage doc
  Code section.
- Tests: `tests/workspace.rs` +1 sanitize test (live kept; missing,
  traversal, malformed dropped; soft-deleted repo drops its tabs).
- Verification: targeted cargo (`build` 22, `build_service` 18,
  `workspace` 8 passed); `cargo check --all-targets` clean; vitest
  Build suites 18 passed (full run 353 passed + my 1 fixed failure →
  re-run of Build dir green; full-suite count in final BN-10 run);
  `npm run build` PASS; no TS errors in `studios/build`. Not verified
  headless: visual layout, tab restore in running app, tauri:dev.
- Next: BN-3 highlight overlay/bracket/occurrence (X2), editor settings,
  read-only lock, large-file degraded mode.

### 2026-12-30 — BN-3 highlight overlay + editor settings complete (checkpoint)
- Backend: `BuildEditorSettings` in `build_service` (settings-table key
  `build.editor.settings.v1`; defaults wrap off/font 13/tab 2/auto-close on;
  get sanitizes corrupt/out-of-range stored values field-wise; set validates
  ranges and that a format-on-save command id references a live dev command)
  + commands `get/set_build_editor_settings` (registered) + DTO.
- Pure `code-tokenize.ts`: exact-cover tokenizer (comments incl. lines-start
  `#` except `#[` attributes, strings with escapes, numbers, broad keyword
  set), `wordAtOffset`, `occurrenceRanges` (whole-word, capped),
  `matchingBracket` (skips string/comment tokens, stack-checked),
  `segmentsWithRanges`, `isLargeForHighlight` (512 KiB / 10000 lines) + tests
  (2 failures found & fixed: `#[` attribute misclassification in code, and
  wrong bracket indices in my test expectations).
- Surface integration: overlay `<pre>` synchronized behind transparent
  textarea (scroll-synced gutter+highlight), token colors from tokens only,
  occurrence+bracket-pair highlighting, font-size/tab-size classes applied
  from persisted settings (font 10–24 select, tab 2/4/8 select, Wrap persists),
  per-file session read-only **Lock** toggle, large-file degraded mode
  (highlight off + status note).
- Tests: service +2 settings tests (defaults/round-trip/sanitize/refusals,
  formatter-command liveness); TS `code-tokenize.test.ts` 11 tests.
- Verification: targeted cargo `build` 22 + `build_service` 20 passed;
  `cargo check --all-targets` clean; vitest full **365 passed (30 files)**;
  `npm run build` PASS; no TS errors in `studios/build`. Not verified
  headless: overlay alignment/scroll feel, visual QA, tauri:dev.
- Next: BN-4 symbols/breadcrumbs (X1), quick-open (X3), context strip (X6),
  snippet round-trip + tabstops (X4).

### 2026-12-30 — BN-4 symbols/quick-open/context/snippets complete (checkpoint)
- Backend: `get_build_repo` command+service (surface project lookup).
- Pure modules + tests: `code-symbols.ts` (X1 heuristic extraction:
  fn/function/def/class/interface/type/const-let-var/methods, control-flow
  excluded; `symbolForLine`), `code-search.ts` (X3 subsequence fuzzy with
  segment/consecutive bonuses — 2 test failures found & fixed: gap penalty
  + length tiebreak so `src/main.rs` beats `docs/maintenance.md`),
  `code-snippets.ts` (tabstop expansion `$1/${n:default}/$0` in tab order,
  `languageForPath`, `parseSourceRef`), `code-context.ts` (one-shot
  same-window open-context store).
- Surface: Symbols panel (jump + select name), breadcrumb (path segments +
  current symbol), context strip (branch chip via `get_git_status` +
  pending-context chip with Open-task for task context), Insert-snippet
  picker with tabstop cycling (Tab/Shift+Tab, typing exits), Save-selection-
  as-snippet with `path:line` source ref. CodeView gains Quick open
  (fuzzy, Enter opens best match, Esc/Cmd+P closes). SnippetsView source
  refs that parse as repo files now open the file with a snippet context chip.
- Verification: targeted cargo `build` 22 + `build_service` 20 passed;
  `cargo check --all-targets` clean; vitest full **379 passed (34 files)**;
  `npm run build` PASS; no TS errors in `studios/build`. Not verified
  headless: visual panel layout, tauri:dev.
- Next: BN-5 diff viewer (N3) + split panes (X5).

### 2026-12-30 — BN-5 diff viewer + split panes complete (checkpoint)
- Backend: pure `parse_unified_diff` in `core/build.rs` (modified/added/
  deleted/binary, hunk headers incl. omitted lengths, `\ No newline`
  markers skipped) + `get_repo_diff` service (fixed-argv `git diff
  --no-color -U3 [--cached] [-- path]`, path validated, runner caps) +
  `get_repo_diff` command/registration + `RepoDiff` DTOs.
- Frontend refactor: editor widget extracted to `CodeTextArea.tsx`
  (gutter+overlay+scroll sync) shared by the primary surface and the new
  `SecondaryPane.tsx` (own load/save/dirty state, inline two-step
  discard/close confirms; documented limitation: secondary pane is not
  registered with the workspace dirty guard). `DiffView.tsx` (staged
  toggle, per-file kind badges, hunk/line rendering, binary + truncated
  states). Surface gains **Diff** and **Split…** controls (split picker
  lists repo files excluding the primary).
- Tests: pure diff parser +2; service +1 (real fixture repo:
  unstaged/staged/clean transitions, traversal + NotFound refusals).
  One compile error found & fixed in my test (`l.kind` move → clone).
- Verification: targeted cargo `build` 24 + `build_service` 21 passed;
  `cargo check --all-targets` clean; vitest full **379 passed**;
  `npm run build` PASS; no TS errors in `studios/build`. Not verified
  headless: split layout/scroll sync feel in the running app, tauri:dev.
- Next: BN-6 editor extras (multi-cursor Cmd+D, column selection,
  regex find/replace, auto-indent, auto-close, format-on-save).

### 2026-12-30 — BN-6 editor extras complete (checkpoint)
- Pure `code-cursors.ts`: right-to-left multi-edit application
  (`applyInsert`/`applyDeleteBackward`/`applyDeleteForward` with prefix
  deltas — 3 failures found & fixed: left-to-right mutation with stale
  offsets in code, wrong column-test offset and wrong cursor expectation
  in tests), `nextOccurrenceRange` (wrapping, skips taken), `columnSelections`.
- Pure `code-find.ts`: literal/regex find (case option, invalid-regex typed
  error, zero-width guard, 5000-match cap), wrapping next/prev index,
  right-to-left replacements. Tests for both modules.
- Surface: Find bar (Cmd/Ctrl+F, prev/next/replace/replace-all, live count,
  regex error inline); Cmd/Ctrl+D multi-cursor (typing/backspace/delete/
  Enter apply at all cursors, Esc/arrows clear, status-bar count, extras
  highlighted via new `CodeTextArea.extraRanges`); Alt+drag column
  selection (best-effort `caretRangeFromPoint`, guarded); Tab inserts
  configured indent; Enter auto-indents (+1 after `{([:`); auto-close
  brackets/quotes with skip-over and apostrophe guard (setting-gated);
  Format-on-save select (stored dev commands) — after a successful save the
  formatter runs and formatted content is adopted only if no newer typing
  raced it; formatter failure never blocks the save.
- Verification: vitest Build suites green after fixes; full vitest
  **392 passed (36 files)**; `npm run build` PASS; no TS errors in
  `studios/build`. No backend changes this slice (targeted cargo suites
  unchanged from BN-5: build 24, build_service 21). Not verified headless:
  multi-cursor/column feel in WKWebView, caretRangeFromPoint support,
  tauri:dev.
- Next: BN-7 blame (X7), preview pane (X8), find-references (X9).

### 2026-12-31 — BN-7 blame + preview pane + find-references complete (checkpoint)
- Pure Rust (`core/build.rs`): fixed interrupted BN-7 helpers — `parse_git_blame`
  now caches commit metadata across repeated commits in `--porcelain` output
  and checks `\t` content lines before headers with UTF-8-safe parsing; added
  UTF-8-safe `find_text_match_column` (whole-word + case sensitivity) and
  `truncate_chars`. Tests in `tests/build.rs` +2 (26 passed).
- Service (`core/build_service.rs`): `get_repo_file_blame` (fixed-argv
  `git blame --porcelain` with `-L 1,<cap>` only when file exceeds cap,
  default 2000 / max 5000, repo confinement, empty-file safe, `truncated`
  flag); `search_repo_files` (reuses `list_repo_files` heavy/dotfile skip,
  skips >512 KiB or non-UTF-8 files with `files_skipped` count, default 200 /
  max 500 hit cap). Commands `get_repo_file_blame` and `search_repo_files`
  registered in `commands/mod.rs` + `lib.rs` (read-only); DTOs appended to
  `core-api/types.ts`. Service tests in `tests/build_service.rs` +2 (23 passed).
- Pure TS + tests: `code-blame.ts` + 3 tests (hash/author/date/tooltip),
  `code-preview.ts` + 4 tests (extension detection, `sandbox=""` srcDoc for
  HTML/SVG, Build-owned minimal Markdown block/inline parser with balanced-
  paren URL handling — 1 test failure caught & fixed — and `javascript:`/
  `data:` rejection), `code-context.ts` gains optional `line?: number` for
  file:line jumps.
- Frontend UI: `CodeTextArea.tsx` gains scroll-synced `.code-editor__blame`
  gutter; `PreviewPane.tsx` (React Markdown renderer + `<iframe sandbox="">`
  for HTML/SVG, 512 KiB cap); `ReferencesPanel.tsx` (query + whole-word/case
  toggles + clickable `path:line` hits); `BuildFileSurface.tsx` wires Blame,
  Preview, References, and pending line-jump on load; token-only CSS appended
  to `build.css`. `docs/BUILD-USAGE.md` updated.
- Verification: `cargo check --lib` clean; targeted `cargo test --test build
  --test build_service` → 26 + 23 passed, 0 failed (`cargo check --all-targets`
  currently fails only in parallel Create session's in-flight
  `tests/create_studio.rs:174` `delete_container_to`, not Build-owned);
  `npx tsc --noEmit` clean; `npx vitest run` **443 passed (42 files), 0 failed**;
  `npm run build` PASS. Not verified headless: blame gutter alignment,
  sandboxed iframe rendering in WKWebView, `tauri:dev`.
- Next: BN-8 async dev command runs (polling jobs) + N6 diagnostics parsers
  + X10 problems/diagnostics gutter.

### 2026-12-31 — BN-8 async dev runs + diagnostics parsers + problems/gutter complete (checkpoint)
- Backend (`core/build_service.rs`): in-memory polled job registry
  (`OnceLock<Mutex<HashMap<…>>>`, pruned past 64 finished jobs) with
  `start_dev_run` (re-validates argv/repo/cwd synchronously, spawns
  argv-only with piped stdout/stderr reader threads capped at 256 KiB and a
  waiter thread polling `try_wait` against cancel + timeout), `get_dev_run`
  (returns live snapshot and persists the `dev_command_run` row exactly once
  upon completion), and `cancel_dev_run` (kills process and persists run).
  Commands `start_dev_run`, `get_dev_run`, `cancel_dev_run` registered in
  `commands/mod.rs` + `lib.rs` (emit `workspace-changed` when a run row is
  persisted); `DevRunSnapshot` DTO appended to `core-api/types.ts`.
  Service tests in `tests/build_service.rs` +2 (25 passed).
- Pure TS (`code-diagnostics.ts` + 5 tests): heuristic parsers for
  rustc/cargo, `tsc` (default + `--pretty`), pytest/Python tracebacks, and
  generic `path:line` fallback (URL/timestamp filtered, deduplicated,
  working-dir prefix normalized, 500-item cap — 1 test failure caught &
  fixed for `*Error`/`*Exception` severity classification); per-file
  filtering, line severity ranking, overlay text ranges, and same-window
  reactive store (`set/get/clear/subscribeRepoDiagnostics`).
  `code-tokenize.ts` `segmentsWithRanges` gains optional `diagnosticRanges`
  for wavy squiggle underlines.
- Frontend UI: `DevCommandsView.tsx` uses `start_dev_run` + 250 ms polling
  with **Cancel run**, **Re-run…**, **Clear**, and clickable diagnostics
  (open in editor at line or VS Code); `CodeTextArea.tsx` renders gutter
  markers and overlay squiggles; `BuildFileSurface.tsx` subscribes to repo
  diagnostics and adds the **Problems** toggle and panel (this file vs whole
  repo, heuristic disclaimer); token-only CSS in `build.css`;
  `docs/BUILD-USAGE.md` updated.
- Verification: `cargo check --lib` clean; targeted `cargo test --test build
  --test build_service` → 26 + 25 passed, 0 failed; `npx tsc --noEmit`
  clean; `npx vitest run` **448 passed (43 files), 0 failed**;
  `npm run build` PASS. Not verified headless: live polling feel, squiggle
  rendering in WKWebView, `tauri:dev`.
- Next: BN-9 AI chat (migration, Keychain key commands, reqwest proxy,
  Stage E audit/boundary controls, AiChatPanel + editor AI actions).

### 2026-12-31 — BN-9 AI chat + Stage E controls complete (checkpoint)
- Dependency & migration: added approved `reqwest = { version = "0.13",
  default-features = false, features = ["blocking", "json", "rustls"] }`
  to `src-tauri/Cargo.toml` (compiled clean on Intel Ventura Mac). Added
  `src-tauri/migrations/0013_build_ai_chat.sql` (`ai_chat_session`,
  `ai_chat_message`, `ai_audit`) and bumped `LATEST_SCHEMA_VERSION`
  12 → 13 in `core/persistence.rs`; added v12→v13 upgrade test in
  `tests/persistence.rs`.
- Pure Rust (`core/build.rs`): `validate_ai_base_url` (HTTPS required for
  remote hosts; HTTP allowed only for loopback `localhost`/`127.0.0.1`/
  `[::1]`, no userinfo/query/fragment), `validate_ai_model`,
  `validate_ai_attachments` (count & size caps), `build_ai_wire_messages`,
  `summarize_ai_attachments` (metadata-only audit JSON),
  `extract_openai_chat_reply`. Tests in `tests/build.rs` +2 (28 passed).
- Repository & Service (`core/repositories.rs`, `core/build_ai.rs`):
  session/message/audit CRUD; settings (`build.ai.enabled` default false,
  `build.ai.base_url`, `build.ai.model`) in `settings` table; API key in
  macOS Keychain via `keys::SecretStore` (service `NgWorkbench`, account
  `build-ai-api-key`, never logged/DB-stored/returned to frontend);
  `send_ai_message` enforces enabled gate, explicit attachments, remote
  key requirement, executes `reqwest::blocking` on a fresh OS thread
  (120 s timeout, 1 MiB response cap), records metadata-only `ai_audit`
  row, and persists user/assistant messages. Tests in `tests/build_ai.rs`
  (2 tests using mock `SecretStore` + local `TcpListener` stub HTTP server
  verifying config/key lifecycle, disabled/remote-without-key refusals,
  outbound Bearer header + payload, and metadata-only audit).
- Commands (`commands/mod.rs`, `lib.rs`) & DTOs (`src/core-api/types.ts`):
  registered 11 commands (`get_ai_config`, `set_ai_config`,
  `set_ai_api_key`, `clear_ai_api_key`, `ai_key_status`,
  `create_ai_session`, `list_ai_sessions`, `delete_ai_session`,
  `list_ai_messages`, `list_ai_audit`, `send_ai_message`).
- Frontend (`src/studios/build/`): pure `ai-chat-format.ts` (+3 tests:
  fenced code block extraction, explicit attachment builders, quick-action
  prompt builders, destination host badge); `AiChatPanel.tsx` (settings
  drawer with enable toggle/URL/model/Keychain key set+clear, session
  switcher + two-step delete, metadata-only Audit log view, explicit
  context chips `+ Selection`/`+ File`/`+ Diagnostics`, quick actions
  Explain/Fix diagnostics/Rewrite, preview-before-apply inserting only as
  an unsaved edit); wired `AI Chat` toggle into `BuildFileSurface.tsx` +
  token-only CSS in `build.css`; updated `docs/BUILD-USAGE.md`.
- Verification: `cargo check --lib` clean; targeted `cargo test --test build
  --test build_service --test build_ai --test persistence` → 28 + 25 + 2 +
  11 passed, 0 failed; `npx tsc --noEmit` clean; `npx vitest run` **452
  passed (44 files), 0 failed**; `npm run build` PASS. Not verified
  headless: live macOS Keychain prompt/storage, live external AI provider
  call, WKWebView panel layout, `tauri:dev`.
- Next: BN-10 final audit, full gates, final usage/progress doc updates,
  and final report.

### 2026-12-31 — BN-10 final audit, full gates & docs complete (final checkpoint)
- Static audit across Build Rust (`core/build.rs`, `core/build_service.rs`,
  `core/build_ai.rs`) and frontend (`src/studios/build/*`):
  - Clean on: no `TODO`/`FIXME`/`XXX`/`HACK`; no `console.*`/`println!`/
    `eprintln!`/`dbg!` in production code; no direct `@tauri-apps` or
    `invoke(` outside `src/core-api/client.ts`; no cross-studio imports;
    no inline `style={}`; no raw hex/rgb/hsl colors in `build.css`; no
    `dangerouslySetInnerHTML`/`innerHTML`/`eval`/`new Function`; no
    panics on user data (only piped stdout/stderr `take().expect(...)` in
    `run_capped`); all 53 frontend `command(...)` names in `studios/build/`
    verified registered in `src-tauri/src/lib.rs` `generate_handler![]`;
    no API key logging or DB persistence.
  - Found and fixed 3 hardening items during audit:
    1. `src/studios/build/build.css:803` used undefined `var(--font-sans)`
       → fixed to `var(--font-body)` (all 15 CSS custom properties in
       `build.css` verified defined in `src/design/tokens.css` or
       `build.css`).
    2. `src-tauri/src/core/build_service.rs` `run_capped` did not set
       `GIT_TERMINAL_PROMPT=0` when invoking `git` → added
       `cmd.env("GIT_TERMINAL_PROMPT", "0")` for `program == "git"`.
    3. `src-tauri/src/core/build_ai.rs` `post_openai_blocking` used
       default reqwest redirect policy → set
       `.redirect(reqwest::redirect::Policy::none())` so outbound AI
       requests never redirect away from the audited destination host or
       downgrade scheme.
- Full verification gates (all green after audit fixes):
  - `cargo check --all-targets` → PASS (0 warnings/errors).
  - `cargo test --no-fail-fast` → **378 passed, 0 failed, 1 ignored**
    (live macOS Keychain test in `tests/keys.rs`). Build suites:
    `build` 28, `build_service` 25, `build_ai` 2, `persistence` 11,
    `workspace` 8 — all passed.
  - `npx tsc --noEmit` → PASS (0 errors).
  - `npx vitest run` → **452 passed (44 files), 0 failed** (Build:
    71 tests across 13 files).
  - `npm run build` → PASS (161 modules, `vite build` clean).
- Docs updated: `docs/BUILD-USAGE.md` header and full BN-1–BN-9 Code/AI
  Chat/Dev Commands sections complete; `docs/build-studio-progress.md`
  through BN-10. Shared `progress.md` untouched; no commits or pushes made.
- Remaining manual verification (cannot be verified headlessly):
  - Visual & interactive QA in `npm run tauri:dev` on Intel Ventura
    WKWebView (highlight overlay alignment, blame gutter alignment,
    diagnostic squiggles, Alt+drag column selection, sandboxed HTML/SVG
    iframe preview, split-pane & AI dock layout).
  - Live macOS Keychain save/clear prompt and a live outbound AI chat
    request against a local or remote OpenAI-compatible provider.

### 2026-12-31 — BI-1 file tree CRUD & repo-wide search/replace complete (checkpoint)
- Plan written: `docs/build-studio-ide-plan.md` (BI-1…BI-11, owner-approved
  2026-12-31).
- Pure Rust (`core/build.rs`): `validate_repo_relative_path` (blocks `.git`
  case-insensitively, traversal, backslashes, control chars),
  `path_matches_filter` (comma-separated `*`/`?` globs + substrings),
  `replace_text_in_content` (UTF-8-safe, preserves `\r\n`/`\n`, whole-word
  + case options, preview cap). Tests in `tests/build.rs` +2 (30 passed).
- Service (`core/build_service.rs`): `list_repo_files` now also returns
  visible subdirectories (`dirs`) so newly created empty folders appear;
  added `create_repo_file`, `create_repo_dir`, `rename_repo_path`,
  `trash_repo_path_to`/`trash_repo_path` (collision-free move to `~/.Trash`
  per D-011/D-034), `preview_replace_in_repo`, and `apply_replace_in_repo`
  (stat-checked against `expected_mtime`/`expected_size`, reports conflicts
  without overwriting). Commands registered in `commands/mod.rs` + `lib.rs`.
  Tests in `tests/build_service.rs` +2 (27 passed).
- Frontend (`src/studios/build/`): updated `code-tree.ts` (+test) for
  explicit empty dirs; added `RepoReplacePanel.tsx` (dry-run preview,
  per-file checkboxes, clickable line jumps, conflict-checked apply);
  upgraded `CodeView.tsx` with toolbar + inline row actions (`+File`,
  `+Dir`, `Rename`, two-step `Trash`); token-only CSS in `build.css`.
- Verification: `cargo check --lib` PASS; `cargo test --test build --test
  build_service` → 30 + 27 passed; `npx tsc --noEmit` PASS; `npx vitest run`
  **459 passed (45 files)**; `npm run build` PASS.
- Next: BI-2 debounced `notify` filesystem watcher.

### 2026-12-31 — BI-2 debounced filesystem watcher complete (checkpoint)
- Dependency & backend: added approved `notify = "8"` (v8.2.2) to
  `src-tauri/Cargo.toml`; created `src-tauri/src/core/build_watch.rs`
  (exported in `core/mod.rs`, managed in `lib.rs`) with pure
  `classify_watch_path` (ignores heavy dirs, `.git/objects`, temp/swap
  files; classifies `.git/HEAD`/`index`/`refs` as `GitMeta`) and
  ref-counted `BuildWatchState` debouncing bursts at 200 ms (64-path cap)
  into `build-repo-changed` events. Registered `watch_build_repo` and
  `unwatch_build_repo` in `commands/mod.rs` and `lib.rs`. Tests in
  `tests/build_watch.rs` (2 passed, including live FSEvents + ref-counting).
- Frontend: added `BUILD_REPO_CHANGED_EVENT` to `core-api/events.ts`,
  shared `useRepoWatch.ts` hook, and wired into `CodeView.tsx`,
  `GitStatusPanel.tsx`, `BuildFileSurface.tsx`, and `SecondaryPane.tsx`
  (clean buffers reload silently on disk change; dirty buffers show a
  non-destructive notice; `.git` changes refresh branch/status).
- Verification: `cargo check --lib` PASS; `cargo test --test build_watch`
  → 2 passed; `npx tsc --noEmit` PASS; `npx vitest run` **459 passed (45
  files)**; `npm run build` PASS.
- Next: BI-3 CodeMirror 6 editor core swap.

### 2026-12-31 — BI-3 CodeMirror 6 editor core swap complete (checkpoint)
- Frontend: replaced `CodeTextArea.tsx` with `CodeMirrorEditor.tsx`
  (forwardRef, CodeMirror 6) in both `BuildFileSurface.tsx` and
  `SecondaryPane.tsx`. Pure `code-cm-config.ts` (+Vitest tests) provides
  language detection (`languageExtensionForPath`/`languageLabelForPath`),
  CSS-token-only syntax highlighting (`buildSyntaxHighlight`), diagnostic
  mapping (`buildCmDiagnostics`), and snippet template normalization
  (`normalizeSnippetTemplate`). CodeMirrorEditor supplies virtualized
  viewport, line numbers, fold gutter, bracket matching, history,
  rectangular selection, `@codemirror/lint` diagnostics, aligned blame
  gutter (`GutterMarker`), native multi-cursor (`Cmd/Ctrl+D`,
  `Alt+drag`), tabstop snippets, and an imperative handle
  (`focus`/`getSelection`/`jumpToLine`/`selectRange`/`replaceSelection`/
  `insertSnippet`/`addNextOccurrence`/`getView`).
- Feature mapping: `textareaRef` → `editorRef` handle; `cursorOffset`/
  `onCursorOffset` → `onCursorChange`; `onChangeText` drops the `el`
  param (cursor now via `onCursorChange`); `blameByLine`/`diagnostics`
  passed through; `extraRanges`/`columnSelections`/`applyMultiEdit`/`nextOccurrenceRange`
  replaced by CodeMirror's native multiple selections and rectangular
  selection; custom key handling (Tab indent/tabstops, Enter auto-indent,
  auto-close brackets, Cmd+D, Cmd+S, Cmd+F) delegated to CodeMirror
  keymaps via `onSaveShortcut`/`onFindShortcut`; find/replace, AI apply,
  snippet insert, save-selection-as-snippet, jump-to-line/symbol all use
  the handle. `code-diagnostics.ts` gains a `CodeDiagnostic` type alias
  for the config layer.
- `CodeTextArea.tsx` file kept present until BI-3 is fully verified.
- Verification: `cargo check --all-targets` → clean; `cargo test
  --no-fail-fast` → all Build suites pass (build 30, build_service 27,
  build_ai 2, build_watch 2, persistence 13, workspace 8); one
  pre-existing failure in parallel-session `tests/container_search.rs`
  (not Build-owned); `npx tsc --noEmit` → PASS (0 errors); `npx vitest
  run` → **475 passed (47 files), 0 failed** (Build: 75 tests across
  13 files including code-cm-config); `npm run build` → PASS.
- Not verified headless: visual layout in WKWebView, blame gutter
  alignment, CodeMirror scrolling/zoom feel, `tauri:dev`.
- Next: BI-4 Rust LSP client (`core/build_lsp.rs`).
