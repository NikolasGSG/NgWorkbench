# Build Studio — Next-Generation Upgrade Plan (PROPOSAL, awaiting owner approval)

Status: **APPROVED 2026-12-30 — owner picked ALL of X1–X10 plus AI chat and the full editor set (§12). Implementation in slices BN-1…BN-10. Embedding tracks (§7) deferred/excluded.**
Date: 2026-12-30. Baseline: Build studio BLD-1…BLD-9 implemented
(`docs/build-studio-plan.md`, `docs/build-studio-progress.md`,
`docs/BUILD-USAGE.md`): repo links, read-only Git status, `code`-CLI
coordinated-window handoff, consent-gated argv dev commands with run
history, commit–task links with suggestion rules, issues, releases,
snippets + env notes. This plan proposes what comes next, including the
"integrated VS Code inside the app" question — which the governing docs
(D-003, FULL-APP-PLAN §2.4/§3.3, ARCHITECTURE O-07) explicitly gate behind a
feasibility/licensing/security decision. Nothing below is implemented until
the owner approves it (and, for embedding, the Phase 0 spike in §3).

## 1. Honest framing: four different things called "VS Code inside the app"

1. **Embed the official VS Code product** — legally fraught. The Microsoft
   VS Code *product build* is under Microsoft's product license (not MIT);
   redistribution/modification and Marketplace use are restricted. This
   plan does **not** propose shipping the official build embedded.
2. **Embed VS Code OSS (`code-oss`, MIT)** — e.g. a locally spawned
   `openvscode-server`/code-oss web build served to a Tauri webview on
   loopback. Licensing-clean in principle, but: hundreds of MB binary,
   Intel-x64 macOS 13 availability must be proven, a loopback listener
   (breaks today's "no listening sockets" audit posture — needs an
   explicit security approval, random port + per-launch token), WKWebView/
   Ventura compatibility unproven, and a permanent patch/update burden.
3. **Build our own code surface** (file tree + editor + diff) inside
   NgWorkbench, Monaco-free or Monaco-based later. Not VS Code and never
   labelled as such; fully within our control, reuses the Create editors'
   safe-save/dirty-guard machinery. This is the reliable path to
   "code work without leaving the app."
4. **Deepen the coordinated window** (current BLD-3): richer `code` CLI
   handoff + a small first-party VS Code *extension* (user-installed,
   OSS/VSX) that exchanges context through a repo-local bridge file —
   no network, no embedding claim.

Recommendation: **do (3) now, spike (2) vs (4) in Phase 0, decide with
measurements.** (1) is excluded.

## 2. Goals / non-goals

Goals: (a) code reading/editing without leaving NgWorkbench for everyday
tasks, with VS Code one click away for the heavy work; (b) live, streaming
dev-command execution with parsed, clickable diagnostics; (c) read-mostly
Git intelligence (diffs, commit detail, changelog drafting) with any write
operation previewed and consented like Plan rules; (d) context carried both
ways (task → editor/brief → commit → release) without network or accounts;
(e) keep every current invariant: local-only, argv-only execution, repo
confinement, no silent writes, typed errors, four gates per slice.

Non-goals: embedding the official VS Code build or its Marketplace;
cloud/remote development; AI features (Stage E gate — provider/boundary
approval first, §7); Git push/pull/fetch or any network Git; auto-fixing
code; replacing the user's editor for deep work (debugging, extensions).

## 3. Phase 0 — Feasibility spike for embedding (decision gate, no product code)

Deliverable: a written spike report + measurements, then an owner decision.
Questions to answer with evidence, not assertions:
- Licensing: confirm code-oss (MIT) vs product-build terms; Open VSX vs
  Marketplace extension constraints; what our binary may ship.
- Availability: does a maintained code-oss/openvscode-server build exist
  for macOS 13 Intel (x86_64) that runs offline? Download size, extraction
  size, cold-start time on this machine (measured).
- Embedding mechanics in Tauri 2: child webview vs separate
  `WebviewWindow` at loopback URL; CSP needed; auth-token injection;
  behaviour when the server process dies (restart UX).
- Security review: loopback-only bind, per-launch random token, no other
  listeners, process-tree cleanup on app quit, threat notes for the audit.
Exit criteria: go/no-go per option (embed OSS / extension bridge / neither)
with numbers. **No embedding code is written before this gate.**

## 4. Phase 1 — Integrated code surface (no VS Code binary needed)

The reliable core upgrade; independent of the Phase 0 outcome.

- **N1 Repo file tree + read-only viewer.** Tree inside the canonical repo
  (reuse `files::scan_project`-style walk, `.gitignore`-aware-lite:
  skip `.git`, dot-dirs, symlinks; caps on entries/depth). Clicking a file
  opens a `build_file` tab (new tab entity — shell handoff H3 becomes a
  required slice here: `workspace.rs` sanitize, `ArtifactSurface`,
  `Inspector`, new-window resolution). Viewer: UTF-8/size guards identical
  to `read_text_file`; line numbers; go-to-line; find in file.
- **N2 Integrated editor (text-first).** Editing in the tab reusing the
  Create editors' contract: dirty dot + workspace close guard, safe save
  (expected mtime **and** size, backup-before-overwrite once editors E4
  lands — sequence after that slice), conflict view instead of overwrite.
  No syntax-highlighter dependency initially (plain textarea + line
  numbers, like the Document editor's source pane); a Monaco evaluation
  is a separate, later dependency decision.
- **N3 Diff viewer.** Pure unified-diff parser (Rust + TS mirror tests):
  staged/unstaged per-file diff from fixed-argv `git diff` (`--staged`,
  `-U3`, `-z` paths), side-by-side-ish rendering (added/removed/context
  rows), "unchanged file" and binary-file honest states. Read-only.
- **N4 Open-in-context everywhere.** File tree/diff/diagnostics all gain
  "Open in VS Code" (current mechanism) and "Copy path:line".
Acceptance per slice: four gates + `tauri:dev` owner click-through; never
claim VS Code parity from a text editor.

## 5. Phase 2 — Live dev environment

- **N5 Async command runs with streaming output.** Replace blocking
  `run_dev_command` with a job runner: start → job id; poll/SSE-style
  Tauri events (`build-run-output`) stream appended output (capped);
  cancel button (kill process group); completion records the same
  `dev_command_run` row. Multiple concurrent runs allowed, each labelled.
  Consent still precedes the first start; cancel is always available.
- **N6 Diagnostics parsing.** Pure parsers turn run output into clickable
  diagnostics (`path:line:col: message`, severity) for the common local
  toolchains: rustc/cargo, `tsc`, pytest/unittest, generic `path:line`
  fallback. Clicking opens the file tab at the line (N1/N2) or VS Code.
  Parsers are labelled heuristics — unknown lines stay plain output.
- **N7 Command chains + env profiles.** A stored command may become a
  *sequence* (run steps in order, stop on first failure, per-step output)
  and may carry per-repo env vars (stored in DB, shown in consent panel,
  never printed in full if flagged secret — secrets stay out of the DB by
  default; values only, Keychain is a named future decision).
- **N8 Terminal-lite panel.** A persistent bottom panel hosting the last
  run's output with scroll-back, re-run, and clear — the "integrated
  terminal feel" without pretending to be a shell. A real PTY/shell is
  explicitly out (shell execution was refused by design in BLD-4).

## 6. Phase 3 — Git & release intelligence (read-mostly)

- **N9 Commit detail.** `git show --stat`/name-status for a hash: files
  touched, insertions/deletions, full message; link/unlink from the detail;
  "open first changed file in VS Code".
- **N10 Changelog drafting.** From a release: commits between two tags or
  refs (read-only `git log refA..refB`), grouped by conventional-commit
  prefix (`feat:`/`fix:`/…) into a draft the user edits before saving into
  release notes. Nothing is written to the repo.
- **N11 Branch & worktree overview.** Local branches (last-commit age,
  upstream, merged-or-not where cheaply known) and `git worktree list`
  read-only; jumping a branch to VS Code. Branch *switching* is a write
  op: only as a consented, previewed action ("you have N uncommitted
  files; switching may conflict — show preview first"), mirroring Plan
  rules preview. Default: no writes.
- **N12 Health signals.** Uncommitted-change age is unknowable without a
  watcher (say so); instead: stale-branch list, large tracked files
  (`git ls-files` sizes), missing `.gitignore` for known junk names —
  report-only, never auto-clean.

## 7. Phase 4 — Bridge or embed (conditional on Phase 0)

Pick exactly one:
- **Extension bridge (likely recommendation):** a small first-party VS Code
  extension (TypeScript, built+packaged by us, installed by the user from a
  local `.vsix`/Open VSX listing — user action, never silent). It watches a
  repo-local bridge file (`.ngworkbench/bridge.json`, written only with
  owner consent from the Build view) containing {project, task, file, line}
  and opens it; it can write back {current file, diagnostics count} on
  command. No sockets, no telemetry, works offline. Distribution/update
  story documented before building.
- **Embedded code-oss:** only if the spike shows acceptable size/startup
  on this Intel/Ventura machine and the owner approves the loopback-server
  security posture. Ships behind the same Build tabs as N1/N2 (surface
  first, editor engine swap later).
Either way VS Code remains a companion; NgWorkbench project context
(tasks/issues/releases) stays the differentiator.

## 8. Phase 5 — Shell integration & polish

- Palette quick-open for repos/files/issues (H2), Sidebar VS Code status
  from live detection (H1), Inspector/backlinks for Build records (H3
  completion), FTS search over snippets/issues/file names (H6), fold
  `build.css` into `shell.css` when unfrozen (H4).
- Performance/a11y pass: tree/diff/diagnostics caps measured on this
  machine; keyboard paths; reduced-motion; screen-reader labels audit.
- AI: **not in this plan.** If ever proposed, it needs its own owner gate
  (provider, data boundary, audit trail per FULL-APP-PLAN Stage E) — local
  heuristics above deliberately need no model.

## 9. Risks (top)

| Risk | Mitigation |
|---|---|
| Embedding licensing/size/startup failure | Phase 0 spike with kill criteria; default fallback is N1–N3 + extension bridge. |
| Loopback server security (if embedded) | Token per launch, loopback bind only, process cleanup, documented threat model, owner approval gate. |
| Editor data loss | Reuse Create safe-save (mtime+size, backup-before-overwrite, conflict view); sequence N2 after editors E4. |
| Scope creep into a second IDE | Non-goals (§2); every slice ships behind the four gates with owner `tauri:dev` checks. |
| Parallel-session collisions (live now) | Build-owned files first; shell changes (tabs/palette/inspector) as explicit handoff slices coordinated with the shell owner session. |

## 10. Decisions needed from the owner

1. Approve Phases 1–3 + 5 (no embedding) as the next Build work — yes/no/pick parts?
2. Authorize the Phase 0 embedding spike (measurements + licensing memo, no product code)?
3. If embedded later: accept a loopback-only local server process with a
   per-launch token, or prefer the extension bridge (no listener)?
4. Any Git *write* actions ever (branch switch/commit), always previewed +
   consented — or keep Git read-only forever?
5. Editor ambition: text-first (N2) shipping sooner, or wait and evaluate
   Monaco (new dependency) up front?

**Awaiting owner approval. No code will be written from this plan until
approved (per-slice answers welcome).**

## 11. Owner decision (2026-12-30) + additional feature proposals

Owner decision: **build the full own code surface from scratch** — Phase 1
(§4) is the approved direction; embedded VS Code / extension bridge (§7)
are deferred. Before starting, the following additional features are
proposed on top of §4 (N1–N4). Recommendations marked ★ include in the
first surface release; ☆ stretch/later. All are no-new-dependency unless
noted; each gets pure-module tests + the four gates like every slice.

### Proposed for v1 of the surface
- **X1 ★ Symbols outline + breadcrumbs.** Heuristic per-language symbol
  extraction (fn/class/def/interface/const/…) over the open file, listed in
  a side panel; click jumps. Breadcrumb header: folder › file › symbol.
  Pure TS parser with tests; labelled heuristic (no LSP claim).
- **X2 ★ Lightweight syntax-highlight overlay + bracket matching.**
  Token-highlighted `<pre>` synchronized behind a transparent textarea
  (scroll-synced), token-only CSS, no dependency. Bracket pairs highlight
  on cursor; auto-close brackets/quotes toggleable. This must be measured
  on large files first (caps/windowing like Create editors) — if it feels
  slow on the target machine, ship plain and revisit Monaco separately.
- **X3 ★ Quick-open (fuzzy file finder).** Local `Ctrl/Cmd+P` inside the
  surface: fuzzy-match repo file paths (pure subsequence scorer, tested),
  Enter opens. Shell Cmd+K stays untouched.
- **X4 ★ Snippet round-trip.** "Insert snippet" picker in the editor
  (from existing Build snippets, cursor insertion, undoable via the dirty
  model) and "Save selection as snippet" (creates a snippet with source
  ref `path:line`). Ties existing Build records into the editor.
- **X5 ★ Split view.** Editor split into two panes (file+file or
  file+diff), toggleable, each pane independently tabbed/scrolled.
- **X6 ★ Context strip.** When a file is opened from a task, commit,
  issue, or diagnostic, a header chip shows that context with an
  Open-task button — the two-way context carryover that differentiates
  the surface from any standalone editor.

### Proposed as stretch (after v1 proves out)
- **X7 ☆ Git lens (blame gutter).** Read-only `git blame` per line for the
  open file (author/date, capped, toggleable), via the existing fixed-argv
  runner. Impressive but the first thing to cut under time pressure.
- **X8 ☆ Artifact preview pane.** For `.html`/`.svg`/`.md` files: safe
  sandboxed preview (no scripts; Markdown via a Build-owned minimal
  renderer, never raw-HTML injection). Depends on a security review of
  the sandbox attributes.
- **X9 ☆ Find-references-lite.** Word search across the repo (capped,
  ignore-lite walk, pure matcher) from the symbol under the cursor;
  results panel opens file:line. No LSP/index database.
- **X10 ☆ Diagnostics gutter.** Depends on Phase 2 async runs (N5/N6):
  squiggle-underline ranges from parsed diagnostics in the overlay,
  Problems panel below the editor.

### Explicitly not proposed
Monaco/code-oss embedding (separate dependency decision if X2 measured
poorly), a real PTY/shell, LSP servers, AI completion (Stage E gate).

**Awaiting owner picks on X1–X10 (or "all ★, defer ☆") before BLD-N1 starts.**

## 12. Approved scope (owner, 2026-12-30) — decisions + slice plan

Owner answers: **all X1–X10**; **real workspace tabs** for files (shell
changes authorized for this: `core/workspace.rs` tab validation,
`ArtifactSurface`, `Inspector`, new-window project resolution — minimal,
append-style, re-read before edit); **full editor set**; **AI chat**:
user-configured OpenAI-compatible base URL, API key in **macOS Keychain via
backend** (existing `keyring` dep; frontend set/clear only, never reads the
key back), **reqwest (rustls) backend proxy** (new dependency explicitly
approved; crate already in the local registry cache), **explicit
attachments only** (nothing sent unless attached via visible chips).

### Tab entity design
`build_file` tab, `entity_id = "<repo_id>::<relative_path>"` (repo ids are
UUIDs, split on the first `::`). `ArtifactSurface` renders the Build-owned
`BuildFileSurface` for these tabs (mirrors the existing `container` tab
precedent); the surface registers its dirty guard with the workspace
registry (existing `registerEditorGuard` + shell `UnsavedChangesDialog`),
registers its tab title (file name), and saves through Build commands.
Session sanitize: `workspace.rs` gains a `build_file` arm verifying the
repo is live and the file exists inside the canonical repo.

### Backend additions (all Build-owned unless noted)
- Repo files: `list_repo_files` (walk via existing `files::scan_project`
  on the canonical repo + heavy-dir skip set + entry cap + `truncated`
  flag), `read_repo_file` (existing `files::read_text_file` guards),
  `save_repo_file` (expected mtime **and** size checked; Conflict writes
  nothing; atomic write via `files::write_text_file`), `get_repo_file_info`
  (Inspector title/exists), `get_repo_file_blame` (X7, fixed-argv
  `git blame --porcelain -L` capped), `get_repo_file_diff` (N3, fixed-argv
  `git diff` staged/unstaged), `search_repo_files` (X9 word search, caps).
- Async runs (N5): `start_dev_run` returns a job stored in memory
  (process + capped buffer behind a mutex map); `get_dev_run(job_id)`
  polls status/output tail; `cancel_dev_run` kills. Completion writes the
  same `dev_command_run` row. Frontend polls every 250 ms while running.
- AI (BN-9): migration (next free number; was 13 at plan time) adds
  `ai_chat_session`, `ai_chat_message`, `ai_audit`. Settings (non-secret)
  in existing `settings` table via repository get/set: `build.ai.base_url`,
  `build.ai.model`, `build.ai.enabled`. Key: Keychain service
  `NgWorkbench`, account `build-ai-api-key` (backend commands
  `set_ai_api_key`/`clear_ai_api_key`/`ai_key_status` → bool only).
  Proxy: POST `{base_url}/chat/completions` {model, messages} with
  Bearer key, 120 s timeout, response size cap; errors typed
  (IntegrationUnavailable for network/HTTP, Validation for bad config).
  Audit row per send: host of base_url, model, attachment labels + char
  counts, prompt chars, response chars, created_at — never the key.
  Chat history is stored (sessions/messages) as ordinary user data in the
  encrypted DB; the audit table stores metadata only.
- Editor settings: `build.editor.*` keys in `settings` (wrap, font size,
  tab size, auto-close, formatOnSaveDevCommandId) via
  `get_build_editor_settings`/`set_build_editor_settings` commands
  validating ranges in Rust + TS mirror. No settings in repo files.

### Frontend (all in `src/studios/build/`, token-only CSS in `build.css`)
Components: `CodeView.tsx` (studio Code tab: repo tree + quick-open),
`BuildFileSurface.tsx` (tab surface: header/context strip, editor,
find bar, problems/diagnostics strip, blame toggle, preview pane,
split pane, AI dock host), `FileTree.tsx`, `QuickOpen.tsx`,
`SymbolsPanel.tsx`, `DiffView.tsx`, `PreviewPane.tsx`, `BlameGutter` (in
surface), `AiChatPanel.tsx`, `EditorPane.tsx` (overlay highlight,
multi-cursor/column selection, occurrence highlight, auto-close/indent,
tabstops). Pure modules: `code-tokenize.ts` (highlight X2),
`code-symbols.ts` (X1), `code-find.ts` (find/replace literal+regex,
next-match Cmd+D), `code-diff.ts` (N3 parser mirror), `code-blame.ts`
parse (Rust returns structured rows; TS formats), `code-search.ts`
(X9 match scoring/fuzzy X3), `code-editor-settings.ts`,
`code-diagnostics.ts` (N6 parsers), `ai-chat-format.ts` (message/context
builders). Every pure module has Vitest tests beside it.

### Editor feature set (approved "full set")
X1 outline+breadcrumbs · X2 overlay highlight+bracket match+auto-close ·
X3 quick-open · X4 snippet insert/save-selection(+tabstops $1..$9) ·
X5 split panes · X6 context strip · X7 blame gutter · X8 preview pane
(sandboxed iframe `sandbox=""` — no scripts — for html/svg; Build-owned
minimal Markdown renderer) · X9 find-references-lite · X10 diagnostics
gutter/problems (needs BN-8) · multi-cursor Cmd+D · column selection
(Alt+drag) · occurrence highlighting · find/replace literal+regex ·
auto-indent on Enter · editor settings (wrap/font/tab/auto-close) ·
per-file read-only lock · large-file degraded mode (highlight/blame off
over thresholds) · format-on-save via stored formatter DevCommand
(explicit setting; failure never blocks the save, reported inline) ·
undo/redo bounded history · go-to-line/symbol · AI dock actions
(explain selection, fix diagnostics, replace-selection-with-code preview:
response code shown, Apply inserts as unsaved edit, never auto-saves).

### Slices (four gates each, checkpoint in build-studio-progress.md)
| Slice | Content |
|---|---|
| BN-1 | Backend repo-file list/read/save/info + commands + tests; DTOs. |
| BN-2 | Workspace-tab wiring (workspace.rs/ArtifactSurface/Inspector/new-window) + CodeView/tree + BuildFileSurface viewer/editor core (save+guard+goto line) + usage doc. |
| BN-3 | X2 overlay tokenizer + bracket/occurrence highlight; editor settings commands+UI; read-only lock; large-file degraded mode. |
| BN-4 | X1 symbols/breadcrumbs, X3 quick-open, X6 context strip, X4 snippet round-trip + tabstops. |
| BN-5 | N3 diff service+parser+view; X5 split panes. |
| BN-6 | Editor extras: multi-cursor Cmd+D, column selection, find/replace regex, auto-indent, auto-close, format-on-save. |
| BN-7 | X7 blame, X8 preview pane, X9 find-references. |
| BN-8 | Async runs (polling jobs) + N6 diagnostics parsers + X10 problems/gutter. |
| BN-9 | AI chat: migration, Keychain key commands, reqwest proxy, audit, AiChatPanel + editor AI actions. |
| BN-10 | Final audit, full gates, usage docs, report. |

### Risks specific to this scope
reqwest availability/build (cached crate; verify at BN-9 start, fallback =
report and stop AI slice, never fake it) · shell-file churn from parallel
sessions (minimal appends, re-read before edit; BN-2 is the only
shell-touching slice) · overlay-highlight performance on large files
(thresholds + measurement, plain fallback) · AI data leakage (explicit
attachments, audit metadata, loopback-vs-cloud is the user's base_url
choice, shown in UI) · editor save conflicts (mtime+size, no silent
overwrite, existing guards).
