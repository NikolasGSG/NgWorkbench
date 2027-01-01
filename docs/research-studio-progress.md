# Research studio — work log (parallel session)

Scope: Research studio only. Create-studio files, `docs/editors-upgrade-plan.md`,
and `progress.md` belong to the parallel session and are not edited here.
Plan: `docs/research-studio-plan.md`.

## 2026-12-30 — Phase 1: plan only (no source edits)

- `git status` checked before starting: working tree already carries the parallel
  session's uncommitted Create/Plan work (listed in the session report). No
  git state-changing commands run at any point.
- Read in full: `progress.md`; all of `docs/` (ARCHITECTURE, DECISIONS,
  TRACEABILITY, FULL-APP-PLAN, PHASE-SEQUENCE, RELOCALIZATION-PLAN,
  SERVER-OPERATIONS, S1-INSTALL-PLAN, STUDIO-HANDOFF, TOOLING, EDITOR-USAGE,
  editors-upgrade-plan); `development_plan.md`; `NgWorkbench/README.md`.
- Read research-relevant source: `src/studios/research/index.tsx` (placeholder),
  studio registry/manifest, `core-api/{client,types,errors,events}.ts`, shell
  surfaces that touch notes (`ArtifactSurface`, `Sidebar`, `Inspector`,
  `CommandPalette`, `WorkArea`, `App`), `workspace/{state,context,close-guard}`,
  design tokens; Rust `domain.rs` (Note), `repositories.rs` (notes),
  `graph.rs`, `search.rs`, `files.rs`, `create_studio.rs` (pattern reference,
  read-only), `persistence.rs`, `workspace.rs`, `integrations.rs`, `error.rs`,
  `commands/mod.rs` (note/decision/graph/search sections), `lib.rs`,
  migrations 0001–0008 (0005–0007 skimmed for numbering), `Cargo.toml`,
  `package.json`, and note-touching tests (`domain`, `repositories`,
  `workspace`, `graph`, `phase5`).
- Deliverable: `docs/research-studio-plan.md` (new) — goals/non-goals, current
  state with file evidence, keep/change/drop/ask-owner table, gate groups (no
  file-format change; one additive DB migration with samples; no new dependency;
  browser/AI outside the local app), specs, architecture incl. the shared-file
  edit list, slices R0–R7 with tests and `tauri:dev` acceptance, quality
  targets, risks, and 10 owner questions with recommendations.
- Key findings recorded in the plan: notes are metadata-only today (create
  writes no file; open shows placeholder text); no source entity exists;
  tag/tagging tables have no code; search indexes note title+path only;
  `write_text_file` silently recreates missing files (research save must treat
  missing as Conflict); migration 0009+ numbering is reserved by the Create
  plan, so the research migration number is fixed at build time (slice R0).
- Verification: no source changed, so no tests/build run. Baseline numbers in
  the plan are quoted from `progress.md` checkpoints (2026-12-30), explicitly
  marked not re-run: the parallel session is actively editing the tree.
  UI was not viewed (`tauri:dev` not started — Phase 1 is plan-only, and dev
  servers started by others must not be touched).
- Status: **Phase 1 complete — awaiting owner approval before any Phase 2 code.**

## 2026-12-30 — Owner approval; Phase 2 begun. R0 coordination check

- Owner approved the plan ("Approved you may begin writing the code"); §11
  recommendations apply (Q1 reading-note file, Q2 plain+BibTeX, Q3 manual URL,
  Q4 literal search, Q5 trash now/restore later, Q6 plain editor v1, Q7
  Research/Reading/Idea/Meeting templates, Q8 drafts/backups in R6, Q9 list
  graph v1, Q10 decisions stay in Plan).
- R0 findings (re-checked `git status`, migrations dir, Create tree):
  migrations on disk end at `0008_containers.sql`; `LATEST_SCHEMA_VERSION=8`;
  no Create `editor_workspace.rs`/E3 backend has landed yet. **Decision:
  Research takes the next free number on disk, `0009_research_sources.sql`.**
  The Create session must renumber its planned 0009–0012 to 0010–0013 when it
  builds E3+ (flagged in the final report; `docs/editors-upgrade-plan.md` is
  theirs and was not edited).
- Shared files to be touched (append-only/small, re-read before each edit):
  `commands/mod.rs`, `lib.rs`, `core/persistence.rs`, `core/repositories.rs`,
  `core/domain.rs`, `core/graph.rs`, `core/workspace.rs`, `core/search.rs`,
  `core-api/types.ts`, `shell/ArtifactSurface.tsx`, `shell/Inspector.tsx`,
  `shell/CommandPalette.tsx`, `design/shell.css`, `tests/persistence.rs`.
- Reality change vs plan §8 R6: Create E3/E4 design has not landed, so R6
  drafts/backups will be implemented note-scoped in `research_studio.rs`
  mirroring editors-plan §6.4 paths (`editor/drafts/<id>/<window>.json`,
  `editor/backups/<id>/…`) for later alignment/generalisation.

## 2026-12-30 — R1+R2: note library backend, editor tab, Notes UI

- Backend: pure `core/research.rs` (slug/paths/templates/tag+source
  validation/literal matcher/open-command builder); `source`/`tag` domain
  types; repositories (touch/title/path/soft-delete, tags, sources);
  `core/research_studio.rs` note services (list with disk facts, create
  file+row with cleanup, read, save with mtime+size conflict and
  missing=Conflict, explicit create-file, rename title/file, delete to
  Trash, external open); commands + registration; `NoteInfo`/`NoteContent`/
  `NoteTemplate`/`Tag` wire types.
- Frontend: `NotesView` (create with templates, table with file status,
  rename, default-app, two-step delete, tag filter), `NoteEditor` tab
  (dirty guard, Cmd/Ctrl+S, save/discard/reload, problem state with explicit
  Create file, status line), ArtifactSurface note dispatch.
- Tests: `tests/research_studio.rs` note cases (create/collision/template,
  legacy missing+create-file, save round-trip + external-change conflict,
  rename/delete) — pass.
- Fix found by tests: BibTeX key surname extraction (`Doe, J.` → `doe`, not `j`).

## 2026-12-30 — R3: tags

- `set_entity_tags`/`list_entity_tags`/`list_project_tags` (case-insensitive
  dedupe, first-seen casing, replace-in-one-transaction); `TagsEditor` chips
  UI in the note editor and source detail; tag filter in NotesView.
- Tests: dedupe/replace/clear/NotFound/validation in `research_studio.rs`;
  `parseTagsInput`/`dedupeTagNames` in `research-format.test.ts` — pass.

## 2026-12-30 — R4: sources + reading notes + citations

- Migration `0009_research_sources.sql` (additive; `LATEST_SCHEMA_VERSION=9`;
  existing `tests/persistence.rs` v7→latest upgrade test exercises v9 and
  passes unchanged). Source CRUD service with auto-created linked reading
  note (file-first, cleanup on failure); delete keeps the reading note.
- Frontend: `SourcesView` + `SourceDetail` (fields, plain citation + BibTeX
  previews with copy buttons, reading-note button, missing-details hints);
  graph/workspace/search/Inspector/palette source integration;
  `open_artifact_in_new_window` gains `research_source` + studio-by-type.
  Also added read-only `get_decision` + decision tab surface so Checks jumps
  to decisions resolve (Plan keeps decision CRUD).
- Tests: source create/update/delete/validation in `research_studio.rs`;
  citation/BibTeX cases in `research-format.test.ts` — pass.

## 2026-12-30 — R5: links, connections, checks, search

- `LinksPanel` (outgoing/backlinks with resolved titles + add-link form over
  existing graph commands) in note editor and source detail.
- `get_research_checks` service + `ChecksView` (broken links, missing files,
  duplicate paths, thin sources, unlinked decisions, orphan notes).
- `search_research` (Rust literal body search, 2 MiB cap, skipped-file count,
  100-hit cap) + `SearchView`; global search index gains source metadata.
- Tests: every checks group + search (incl. reading-note body hit and skip
  count) in `research_studio.rs` — pass.

## 2026-12-30 — R6: drafts, backups, recovery

- Per-(note,window) drafts under `editor/drafts/<note-id>/<window>.json`
  (atomic temp+rename, validated path segments); backup-before-overwrite
  under `editor/backups/<note-id>/<ts>-r<rev>.bak` (failure aborts save,
  prune to newest 10) — paths mirror editors-plan §6.4 for later
  generalisation with Create E3/E4.
- Frontend: debounced draft autosave in `NoteEditor`, recovery banner
  (Recover keeps draft base mtime/size so changed disk still conflicts;
  Discard explicit), draft cleared on save/discard.
- Tests: per-window isolation, discard, traversal rejection, drafts never
  touch the project file, backup bytes + backup-failure abort — pass.

## 2026-12-30 — R7: hardening (partial: no bench, no visual pass)

- Done: empty/loading/error states in every view, labelled controls,
  `role=status/alert` regions, `:focus-visible` token rings, reduced-motion
  CSS, 2 MiB caps everywhere, list/search caps in Rust.
- Not done/not verified: 200-note performance fixture was not measured
  (no bench added); `npm run tauri:dev` was not run and no UI was viewed
  (headless session; parallel sessions may own a running dev server — owner
  visual/keyboard pass still needed). No DOM/component tests (consistent
  with the repo's pure-logic Vitest setup).

## 2026-12-30 — Final verification (this session)

- `cargo test`: **283 passed, 0 failed, 1 ignored** (live-Keychain; count
  includes parallel Build/Create-EditorSettings tests that landed in the
  tree during this work). `cargo check --all-targets`: clean, 0 warnings.
- `npx vitest run`: **308 passed (24 files)**, incl. new
  `research-format.test.ts` (11). `npm run build`: PASS.
- Research Rust suite alone: 11/11 (`tests/research_studio.rs`).
- No `tauri:dev` run; UI not viewed; no dev server started/stopped.
- Coordination flags for the user/other sessions: (1) Research took
  migration 0009 — Create E3+ must renumber planned 0009–0012 to 0010–0013;
  (2) shared files edited append-only/small (listed in R0 above plus
  `get_decision` in commands/lib); (3) R6 draft/backup store is note-scoped
  pending Create E3/E4 generalisation.

## 2026-12-30 — Upgrade approved (Tiers A–C); U0 coordination

- Owner approved a full upgrade (Tier A daily-use, Tier B source depth,
  Tier C knowledge features) and instructed: write the plan, then build.
  Plan: `docs/research-studio-upgrade-plan.md` (new).
- U0 recheck: parallel Build session has landed (`0010_build_studio.sql`,
  `LATEST_SCHEMA_VERSION=10`, build commands appended after Research's in
  `commands/mod.rs`/`lib.rs`). Next free migration = **0011**; all upgrade
  tables (pins/recents, saved views, FTS meta/index) go in one additive
  `0011_research_upgrade.sql`. Create session's planned 0009–0012 now clash
  at 0011 too — flagged in the final report (renumber theirs to 0012+).
- Implementation order: U1 editor (preview/outline/find/jump-to-line,
  tags-in-NoteInfo) → U2 history+pins/recents/home → U3 checks quick-fixes →
  U4 BibTeX/styles/pipeline/restore+bulk/saved views → U5 graph+synthesis →
  U6 FTS+folder import → U7 hardening.

## 2026-12-30 — U1 done: editor preview/outline/find, jump-to-line, tags in NoteInfo

- New pure `note-markdown.ts` (+9 tests): safe block/inline Markdown model,
  headings, task toggle, literal find/replace, `ngw://` link parsing.
- `MarkdownPreview.tsx` (React rendering, external links as labels, task
  checkboxes rewrite source lines), `pending-location.ts` hand-off.
- `NoteEditor`: Source/Split/Preview modes, outline jump, find/replace bar
  (`Cmd/Ctrl+F`), search hits now jump caret+scroll to the line with a notice.
- Backend: `NoteInfo.tags` populated server-side; `NotesView` uses it
  (per-note tag fetches removed).
- Check: research vitest 20/20, `npm run build` PASS, cargo research suite
  11/11. UI not viewed (headless).

## 2026-12-30 — U2 done: version history, pins/recents, Home

- Migration `0012_research_upgrade.sql` (pins, recents, saved views, FTS
  meta/index tables; 0011 was taken by Create container-activity first —
  rechecked on disk before writing). `LATEST_SCHEMA_VERSION=12`.
- Snapshots per save under `editor/history/<note-id>/` (prepare→write→
  finalise, cap 50); `HistoryPanel` with bounded LCS diff + restore through
  the safe save. Pins/recents commands + `PinButton` + `HomeView` (new
  default tab); opened items recorded from `NoteEditor`/`SourceDetail`.
- Check: cargo research suite 13/13 (history + pins/recents/saved/restore
  cases), research vitest 21/21, build PASS. UI not viewed.

## 2026-12-30 — U3 done: delete_link + Checks quick-fixes

- `graph::delete_link` + command (shared graph/commands/lib edits);
  remove buttons in Checks (broken links) and `LinksPanel`.
- Checks quick-fixes: Create file inline (missing), link-to-note inline
  (unlinked decisions), add-tag inline (orphans); duplicate/thin groups keep
  open-jumps with guidance. New `delete_link` Rust test.
- Check: cargo research suite 14/14, research vitest 21/21, build PASS.

## 2026-12-30 — U4 done: BibTeX, citation styles, pipeline, restore+bulk, saved views

- TS: APA/MLA/Chicago citation styles (+tests), saved-view filter parsing,
  duplicate-pair detection. Rust: pure BibTeX parser/formatter in
  `research.rs` (line-numbered errors), import (paste or file, DOI/title
  dedupe, per-entry error report), collision-free `.bib` export, source
  merge (tag union, link re-point/dedupe, drop soft-deleted, reading note
  survives). Status-only command for the pipeline.
- Frontend: Sources pipeline view + bulk status/delete, BibTeX import/export
  box, possible-duplicates merge list, restore lists (notes+sources with the
  recreated-file caveat), Notes bulk tag/delete, saved views in both views,
  deleted-notes restore section, folder-import box (U6 backend).
- Check: cargo research suite 17/17 at this point (BibTeX import/dedupe/
  export/round-trip + merge tests added), research vitest 24/24.

## 2026-12-30 — U5 done: knowledge graph + synthesis

- Backend: `list_project_links`, `create_research_note_from_content`.
- Frontend: pure `graph-layout.ts` (deterministic type rings, degree sizing,
  bounded relaxation, 300-node cap; +tests) and `KnowledgeGraphView` (SVG,
  type filters, zoom, accessible node list); `SynthesisView` (1–2 hop linked
  notes, headings+snippet outline, save-as-note via the new command).
- Check: cargo research suite 18/18, research vitest 29/29.
  (`npm run build` passed at the end of U5 after a long lock wait against
  parallel sessions; an earlier build attempt failed only on the parallel
  Create session's in-flight `DraftRecovery` edit, not Research code.)

## 2026-12-31 — U6 done: FTS body search + folder import

- Search now refreshes per-note FTS meta (mtime/size) on every query:
  external edits are re-indexed, missing/unreadable files de-indexed and
  counted as skipped; hits resolve line numbers via the literal matcher.
- Folder import adopts `.md` files (≤1000, ≤2 MiB, UTF-8, collision-free,
  H1-or-filename titles) with imported/skipped-existing/skipped-invalid
  counts. Tests: external-edit re-index, title hit, import skips — pass
  (cargo research suite 20/20).
- Note: Create E3 (`editor_workspace.rs`) landed in-tree during U4–U6;
  Research draft/backup store remains the note-scoped mirror of editors-plan
  §6.4 paths pending a shared generalisation (recorded, not blocking).

## 2026-12-31 — U7 final verification

- `cargo test --no-fail-fast`: **333 passed, 0 failed, 1 ignored**
  (live-Keychain). Mid-verification runs showed 1–3 failures inside the
  parallel Create session's in-flight `tests/editor_workspace.rs`; those
  were fixed by that session during the window and the final full run is
  green. Research suites alone: cargo `research_studio` 20/20.
- `npx vitest run`: **349 passed (28 files)**, incl. Research
  `research-format` (15) + `note-markdown` (9) + `graph-layout` (5) = 29.
- `npm run build`: PASS. `cargo check --all-targets`: 0 warnings.
- Migration numbering resolved itself: Build took 0010, Create took 0011,
  Research upgrade is 0012 (`LATEST_SCHEMA_VERSION=12`) — no renumbering
  needed by anyone.
- Not verified: `tauri:dev` not run and UI not viewed (headless; parallel
  sessions own any running dev servers). No large-library (200-note)
  benchmark was measured — FTS refresh is bounded by changed files and
  lists/search are capped, but no fixture numbers are claimed. No commits.
