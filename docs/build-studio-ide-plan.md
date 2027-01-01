# Build Studio — IDE Upgrade Plan (BI-1…BI-11)

Status: **APPROVED 2026-12-31 — owner approved all four phases (CodeMirror 6 + file tree CRUD + file watcher + repo search/replace; Rust LSP client; consented Git writes + embedded PTY terminal; streaming AI diff apply + Test Explorer + cross-studio workflows).**
Baseline: Build Studio BLD-1…BLD-9 and own code surface BN-1…BN-10 complete (`docs/build-studio-nextgen-plan.md`, `docs/build-studio-progress.md`, `docs/BUILD-USAGE.md`).
Target machine: Intel x86_64 Mac on macOS Ventura 13.7.8 (Safari 16.6 WKWebView ceiling).

## 1. Decisions explicitly updated by this approval

- **Editor core**: Replace the `<textarea>` overlay with **CodeMirror 6** (MIT, modular Lezer parsers, virtualized viewport, folding, native multi-cursor, lint/tooltip/completion extensions). No Monaco / embedded VS Code.
- **Dependencies approved**:
  - Frontend: `@codemirror/state`, `@codemirror/view`, `@codemirror/commands`, `@codemirror/language`, `@codemirror/search`, `@codemirror/autocomplete`, `@codemirror/lint`, CodeMirror language packs (`javascript`, `rust`, `python`, `json`, `markdown`, `html`, `css`, `sql`, `yaml`, `cpp`, `go`), `@xterm/xterm`, `@xterm/addon-fit`.
  - Rust: `notify` (filesystem watcher), `portable-pty` (opt-in embedded PTY terminal). `reqwest` (rustls) is already present from BN-9.
- **LSP**: In scope via a lightweight Rust stdio JSON-RPC client talking to user-installed language servers on PATH (`rust-analyzer`, `typescript-language-server`, `pyright-langserver`, `gopls`, `clangd`). No runtimes bundled inside NgWorkbench.
- **Git writes**: Local writes (stage/unstage file or hunk, commit, branch create/switch, stash, two-step discard) are in scope behind explicit user actions. Network Git (`fetch`/`pull`/`push`) stays gated behind an explicit confirmation showing remote and branch, never automatic.
- **Terminal**: Opt-in embedded PTY drawer spawned only on explicit user click inside a linked repo folder (never auto-spawned on open), capped session count, bounded scrollback.
- **Invariants unchanged**:
  - Repo confinement on every file read/write/create/rename/trash, LSP edit, and Git path (`.git` protected, symlink escapes rejected, D-011/D-034 trash to `~/.Trash` via testable `*_to` seam — never permanently erase files).
  - Conflict-checked writes (mtime + size; never silently overwrite disk changes).
  - Stage E AI controls unchanged: disabled by default, user-configured base URL (HTTPS remote, HTTP loopback only, redirects disabled), API key in macOS Keychain only (never DB, logs, or returned to frontend), explicit context chips only, metadata-only `ai_audit`, AI edits apply only as unsaved buffer edits.
  - Plain CSS design tokens only in `src/studios/build/build.css` (no raw hex/rgb/hsl colors, no inline `style={}`); `src/core-api/client.ts` is the sole `invoke` door; no cross-studio imports; no `console.*`/`println!`/`eprintln!`; no panics on user data; no git commits/pushes during development blocks; shared `progress.md` untouched (checkpoints in `docs/build-studio-progress.md`).

## 2. Architecture by phase

### Phase 1 — Editor core & workspace hygiene (BI-1…BI-3)
- **BI-1 (File tree CRUD + repo-wide search & replace)**:
  - Rust pure validators (`validate_repo_relative_path` rejecting `.git`, traversal, empty segments, control chars) + services: `create_repo_file`, `create_repo_dir`, `rename_repo_path`, `trash_repo_path_to`/`trash_repo_path` (moves file or directory to `~/.Trash` with collision-free name), `preview_replace_in_repo` + `apply_replace_in_repo` (mtime+size checked per file, caps files/matches, skips heavy dirs/binary/>512 KiB).
  - Frontend: tree actions in `CodeView.tsx` (New File, New Folder, Rename/Move, two-step Trash) and repo-wide Search & Replace drawer in `ReferencesPanel.tsx` / `CodeView.tsx` with literal/regex/case/whole-word/path-filter, per-file diff preview with checkboxes, and explicit **Apply** button.
- **BI-2 (Filesystem watcher with `notify`)**:
  - Rust `core/build_watch.rs`: managed `BuildWatchState` holding one debounced watcher per watched repo (250 ms burst window, skips `.git/objects`, heavy dirs), commands `watch_build_repo`/`unwatch_build_repo`, emitting typed Tauri event `build-repo-changed` (`{ repo_id, paths }`).
  - Frontend: `CodeView`, `GitStatusPanel`, `BuildFileSurface`, and `SecondaryPane` subscribe. Clean open buffers reload transparently; dirty buffers show an external-change banner instead of overwriting unsaved work.
- **BI-3 (CodeMirror 6 editor core swap)**:
  - New `CodeMirrorEditor.tsx` + pure `code-cm-config.ts` (+ Vitest tests), replacing `CodeTextArea.tsx` in both `BuildFileSurface.tsx` and `SecondaryPane.tsx`.
  - Preserves every BN-1–BN-10 capability and upgrades to: virtualized viewport, Lezer language packs, code folding gutter, bracket matching, auto-close, auto-indent, tab size/wrap/font-size/read-only lock, native multi-cursor (`Cmd/Ctrl+D`, `Alt+click`, `Alt+drag` rectangular selection), occurrence highlight, Find/Replace, undo/redo, aligned blame gutter extension (`GutterMarker`), `@codemirror/lint` diagnostics + hover tooltips, `@codemirror/autocomplete` snippet tabstops, and an imperative handle for cursor/selection/jump/replace.
  - Theme uses exclusively `var(--...)` CSS custom properties from `src/design/tokens.css` and `src/studios/build/build.css`.

### Phase 2 — Rust LSP client (BI-4…BI-5)
- **BI-4 (Rust stdio JSON-RPC LSP manager in `core/build_lsp.rs`)**:
  - Pure protocol module: `Content-Length` framing encoder/decoder, `file://` URI <-> repo-relative path conversion (rejecting paths outside repo root), server registry (`rust-analyzer`, `typescript-language-server`, `pyright-langserver`, `gopls`, `clangd`), workspace-edit normalizer + repo confinement validator.
  - Managed `LspState` (per `(repo_id, language)` server process, lazy start, background reader thread routing responses by request ID and emitting `build-lsp-diagnostics` events on `textDocument/publishDiagnostics`, per-request timeout, graceful `shutdown`/`exit`).
  - Offline integration tests using a deterministic mock LSP responder script/pipe.
- **BI-5 (LSP features in CodeMirror 6)**:
  - Commands: `lsp_status`, `lsp_open_doc`, `lsp_change_doc`, `lsp_save_doc`, `lsp_close_doc`, `lsp_definition`, `lsp_references`, `lsp_hover`, `lsp_completion`, `lsp_rename_preview`, `lsp_apply_workspace_edit`, `lsp_code_actions`, `lsp_restart`.
  - UI wiring in `CodeMirrorEditor` & `BuildFileSurface`: live `[LSP]` diagnostics merged with `[Run]` diagnostics in `@codemirror/lint` and Problems panel; hover tooltips; autocomplete; Go-to-definition (`F12`/`Cmd+Click`) and References (`Shift+F12`); cross-file Rename (`F2`) with preview-before-apply; Code Actions (`Cmd+.`) with preview; status-bar LSP pill with Restart.

### Phase 3 — Interactive workflows (BI-6…BI-7)
- **BI-6 (Consented local Git writes)**:
  - Pure patch builder (`build_hunk_patch`) and branch-name validator in `core/build.rs`.
  - Service (`core/build_service.rs`): `git_stage_file`, `git_unstage_file`, `git_stage_hunk` (applies single hunk via `git apply --cached --unidiff-zero` over stdin), `git_discard_file`, `git_commit` (with optional Plan task IDs linked immediately via `link_commit_to_task`), `git_list_branches`, `git_create_branch`, `git_switch_branch`, `git_stash_list`, `git_stash_push`, `git_stash_pop`, and explicitly consented `git_fetch`/`git_pull`/`git_push`. All fixed-argv with `GIT_TERMINAL_PROMPT=0`.
  - UI: per-file & per-hunk Stage/Unstage in `DiffView.tsx`; Commit composer (with task link picker), Branch switcher/creator, Stash drawer, and consented Remote sync panel in `GitStatusPanel.tsx`.
- **BI-7 (Embedded PTY terminal)**:
  - Rust `core/build_pty.rs` (`portable-pty`): opt-in `pty_spawn`, `pty_write`, `pty_resize`, `pty_kill`, `pty_list`, capped at 8 concurrent sessions, bounded output streaming via Tauri events `build-pty-output` and `build-pty-exit`.
  - Frontend `TerminalDrawer.tsx` (`@xterm/xterm` + `@xterm/addon-fit`): collapsible bottom drawer in Build Studio and `BuildFileSurface`, multiple tabs, theme read from CSS custom properties via `getComputedStyle`, explicit **New terminal** button (never auto-spawned).

### Phase 4 — Streaming AI diffs, Test Explorer & cross-studio depth (BI-8…BI-10)
- **BI-8 (Streaming AI chat + hunk-level diff apply)**:
  - Rust `core/build_ai.rs`: `send_ai_message_stream` (OpenAI SSE `stream: true`, emits `build-ai-chunk` / `build-ai-done`, cancellable via `cancel_ai_stream`, 1 MiB response cap, 120 s timeout, no redirects, Keychain key, metadata-only `ai_audit`).
  - Frontend `ai-diff.ts` (+ Vitest tests) + `AiChatPanel.tsx`: live streaming tokens with Cancel, `+ Git Diff` and multi-file explicit context chips, unified diff preview with **per-hunk Accept / Reject** inserting accepted hunks only as an unsaved editor edit.
- **BI-9 (Test Explorer over Dev Commands)**:
  - Pure `code-tests.ts` (+ Vitest tests): parsers for `cargo test`, `vitest`, and `pytest` run results + heuristic test discovery per file + safe argv filter builders.
  - UI: `TestExplorerPanel.tsx` (tree of discovered & last-run tests, Run All / Run Failed / Run Single with consent/saved command) + pass/fail gutter badges in `CodeMirrorEditor`.
- **BI-10 (NgWorkbench cross-studio IDE workflows)**:
  - **Task-scoped workspace recall**: store/restore a Plan task's active repo files & branch context in `settings` (`build.task_context.<task_id>`), so picking a task in Build Studio offers one-click **Restore task files** and **Save current files to task**.
  - **Diagnostic / selection → Issue or Task**: one-click **Create Issue** and **Create Task** buttons on Problems items and editor selections, pre-filled with `file:line`, diagnostic/snippet context, and linked repo.
  - **Release changelog drafting**: in `ReleasesView.tsx`, **Draft from commits & tasks** builds an editable changelog from recent commits and linked Plan tasks since a chosen base commit before saving.

### Final Audit & Gates (BI-11)
- Full static audit across all Build Rust/TS/CSS files, full `cargo check --all-targets`, `cargo test --no-fail-fast`, `npx tsc --noEmit`, `npx vitest run`, `npm run build`, and final doc updates in `docs/BUILD-USAGE.md` and `docs/build-studio-progress.md`.

## 3. Slice order (4 gates each)

| Slice | Content |
|---|---|
| BI-1 | File tree CRUD (create file/dir, rename/move, `~/.Trash` delete) + repo-wide search & replace with conflict-checked preview/apply. |
| BI-2 | Debounced `notify` filesystem watcher + live refresh of tree, Git status, and clean/dirty open buffers. |
| BI-3 | CodeMirror 6 editor swap (`CodeMirrorEditor.tsx` + `code-cm-config.ts`) preserving all BN-1–BN-10 features + folding & virtualized viewport. |
| BI-4 | Rust LSP stdio JSON-RPC manager (`core/build_lsp.rs`) + protocol/lifecycle/mock-server tests. |
| BI-5 | LSP features in CodeMirror 6 (live diagnostics, hover, autocomplete, go-to-def, references, rename preview, code actions). |
| BI-6 | Consented local Git writes (stage/unstage file & hunk, commit + task link, branches, stash, gated remote sync). |
| BI-7 | Opt-in embedded PTY terminal (`portable-pty` + `@xterm/xterm` drawer). |
| BI-8 | Streaming AI chat (SSE) + git-diff/multi-file chips + per-hunk diff Accept/Reject apply. |
| BI-9 | Test Explorer over Dev Commands (`cargo test`/`vitest`/`pytest`) + pass/fail editor gutter markers. |
| BI-10 | Cross-studio workflows: task-scoped workspace recall, diagnostic/selection → Issue/Task, release changelog drafting. |
| BI-11 | Final static audit, full verification gates, usage & progress docs, final report. |
