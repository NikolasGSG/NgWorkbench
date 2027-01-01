# NgWorkbench — Deliver Studio Build Plan

Status: **PROPOSAL (2026-12-31) — plan only, awaiting owner approval. No source
code changed.** Work log: `progress.md`. Related: `docs/FULL-APP-PLAN.md` §2.6
and §4 (Stage F), `docs/operate-studio-plan.md`, `docs/editors-upgrade-plan.md`
(lifecycle/Trash/backup constraints), `docs/research-studio-plan.md` and
`docs/build-studio-plan.md` (studio patterns).
Scope: `NgWorkbench/src/studios/deliver/`, new deliver-owned backend modules,
and additive DB migration `0017_deliver_studio.sql` (expected number; re-checked
at build).
Out of scope: the remaining Create editor slices E10–E19, Operate
(`docs/operate-studio-plan.md`), and any change to existing file formats.

---

## 1. Goals, non-goals, outside the local app

### Goals

1. Turn the 9-line placeholder (`src/studios/deliver/index.tsx`) into the
   studio defined by `docs/FULL-APP-PLAN.md` §2.6: file and version management,
   reporting, a reviewed delivery center, security and recovery, and project
   closeout with lifecycle states.
2. Keep everything local and file-backed: snapshots/exports/imports use plain
   folder bundles (manifest + data + copied files); reports and charts are
   derived HTML/Markdown/SVG; retrospectives are ordinary Markdown `note`
   files; project files on disk are never modified or deleted by Deliver
   except through the existing Trash action for registered files.
3. Reuse the shared platform: backup commands (`export_cache_backup`,
   `validate_cache_backup`, `restore_cache_backup`), app Trash APIs, Research
   delete/restore commands, `files.rs` file service, notes service, artifact
   graph, health/portfolio/time-report services, container history, and the
   shell's typed errors and patterns.
4. Add no new dependency (no zip/tar crate, no PDF/PNG rasterizer, no new
   date library) and no network/telemetry/AI code.
5. Keep the quality bars: typed errors, pure tested logic where it matters,
   explicit confirmations, no overwrites, no silent data loss, caps with
   visible notices, keyboard/label accessibility, documentation per slice.

### Non-goals (this plan)

- Permanent purge / empty-Trash actions. The app never permanently erases
  user files (D-011; editors plan §1/§15 C13); cleanup outside the app is the
  user's Finder action.
- A zip dependency or compressed archive format. Snapshots/exports are plain
  folder bundles so they stay readable and need no new crate (Q1).
- Generating PDF or PNG files. Reports export as HTML/Markdown; print uses the
  WebView/system print dialog with print CSS (no new dependency).
- Encrypted snapshots. The encrypted DB backup boundary stays the existing
  Phase 5 backup; project bundles are plain files in a user-chosen folder,
  matching the exposure of the project folder itself and labelled in the UI.
- External backup targets, cloud sync, scheduled background backups, or
  server restore (server workstream cancelled by D-038).
- Editing file contents from Deliver. Deliver assembles, copies, reports, and
  restores references; editing stays in Create/Research/Operate/Build.
- Automatic template changes from a retrospective or automatic cleanup of
  duplicate/large files. Actions are explicit and confirmed.
- Build repository paths in bundles (linked repos are external absolute
  paths, not project files); AI chat/audit tables are not project records for
  export.

### Outside the local app

No external service is contacted. Backup export and bundle export/import
write/read only user-chosen local folders; opening exported HTML/SVG in a
browser or Preview is the user's action. Restore of the encrypted cache uses
the existing local two-step command.

---

## 2. Evidence read, and where documents disagree

Read before writing: `docs/FULL-APP-PLAN.md` (all, esp. §2.6, §4 Stage F, §5
C12/C13/C16/C17), `development_plan.md` §10, §15–§20, `docs/ARCHITECTURE.md`,
`docs/DECISIONS.md`, `docs/EDITOR-USAGE.md` (backup/Trash/history sections),
`progress.md` through E9; `src/studios/deliver/index.tsx`; shell
(`Sidebar`, `ArtifactSurface`, `Inspector`, `CommandPalette`, `WorkArea`),
workspace context; `core-api/types.ts`; Rust `core/{backup,files,editor_store,
editor_plan,editor_workspace,create_studio,research_studio,containers,
reports,reporting,health,portfolio,build_ai,persistence,repositories,
domain,search,graph,workspace}.rs`; `commands/mod.rs`; `lib.rs`; migrations
0001–0015; related tests (`persistence`, `phase5`, `phase6_gates`,
`create_studio`, `editor_store`, `editor_workspace`, `research_studio`,
`health`, `portfolio`, `reports`).

### Document disagreements — newer evidence wins

| Topic | Older text | Picked |
|---|---|---|
| Where backups live | FULL-APP-PLAN §2.6 lists "backup export/validate/restore (already Phase 5)" under Deliver | Phase 5 put the UI in the Sidebar (`Sidebar.tsx` Local backup) with `export_cache_backup`/`validate_cache_backup`/`restore_cache_backup`. **Deliver adds a Security & recovery tab that uses the same commands**; the Sidebar section stays (no removal; one implementation). |
| Trash management | FULL-APP-PLAN §2.6 lists Trash management; editors plan §1 out-of-scope list | Editors plan explicitly excludes permanent purge/empty Trash. **Deliver lists recoverable trash across studios and restores it; no purge.** |
| Project archive format | FULL-APP-PLAN §2.6 "portable archive of data+files" | No archive crate exists and no new dependency is allowed. **Plain folder bundle** (`manifest.json` + `data.json` + `files/`) is proposed (Q1); a single JSON with base64 is rejected for size/readability; adding a zip crate needs separate owner approval. |
| Lifecycle states | FULL-APP-PLAN §2.6 lists Idea/Active/Paused/Done/Archived "with owner-approved transitions" | `project` has no lifecycle column (`domain.rs:149-159`). Migration 0017 adds `lifecycle` (default `active` for existing rows) + `project_lifecycle_event`; transitions are defined in §4 D9 and asked in Q4. |
| Reports ownership | Plan has time reports, health, portfolio views; development_plan §16 lists progress/status reports and portfolio export | Plan's time/health views stay. **Deliver owns project progress/status reports and portfolio export**, built from existing task/milestone/time/decision/container/package data without changing Plan views. |
| "Restore drills" | `docs/SERVER-OPERATIONS.md` described monthly server drills (cancelled by D-038) | Server drills are moot; **Deliver's local drill = validate a chosen encrypted backup with the cache key + record the result**; an actual restore remains the existing explicit two-step action. |
| Status | `progress.md` header is stale (2026-12-29) | Tail checkpoints (2026-12-31, through E9) win: schema `LATEST_SCHEMA_VERSION = 15`, migrations 0001–0015, cargo 395 passed / 0 failed / 1 ignored, Vitest 475 passed (47 files), build pass. **Not re-run for this planning-only turn.** |

---

## 3. Current state and gaps (file evidence)

| Area | Evidence | Gap |
|---|---|---|
| Deliver studio | `src/studios/deliver/index.tsx` is a 9-line placeholder; registered order 6 in `src/studios/index.ts`. | No views, state, tests, or studio styles. |
| Project snapshots | No snapshot/export/import tables or commands. `core/backup.rs::export_cache` writes an encrypted cache DB copy to a chosen path; `backup::validate_backup` checks integrity/schema/counts; `DbState::restore_from_backup` swaps the live cache. `create_studio::export_container` and `files::export_copy` copy single files collision-free. | No portable project data+files snapshot, no manifest, no history of snapshots, no bundle import. |
| Duplicate/large-file review | `files::scan_project` walks the project root deterministically (hidden entries and symlinks skipped; gives relative path, name, size, mtime). No hashing crate; `file_ref` rows register files (rescan/import). `trash_file` moves a registered file to `~/.Trash` (D-034). | No duplicate/large-file report, no threshold, no size-group content comparison, no cleanup action. |
| Export/import wizard | Only single-file export copy + encrypted DB backup. No manifest, no record selection, no bundle preview/map, no id remap. | Entire wizard is greenfield. |
| Reporting | `core/reports.rs` (time reports: estimates vs actuals, weekly summaries), `core/reporting.rs`, `core/health.rs` (project health status/flags), `core/portfolio.rs` (portfolio health), Plan `TimeReports.tsx`/`HealthView.tsx`. `build_ai.rs` exists (Build only). | No project progress/status report builder, no HTML/Markdown report output, no portfolio export, no generic text export helper outside project roots. |
| Delivery center | Containers (with versions/backups/activity), notes (file-backed), `file_ref`s, decisions, tasks exist. No package/items/status tables or export. | Entire delivery package workflow is greenfield. |
| Security & recovery | Backup commands + Sidebar UI (`Sidebar.tsx`), `backup.rs`; app Trash (containers: `editor_store::write_trash_entry`/`read_trash_metadata`, `create_studio::{trash_container,restore_container,list_trashed_containers}`), Research restore (`list_deleted_research`/`restore_research_note`/`restore_research_source`), deleted projects (`list_deleted_projects`/`restore_project`). Integration ports exist (`integrations.rs`), AI config exists for Build (`build_ai.rs`). | No restore drill record, no central Trash view, no privacy status command/view, no app-data path exposure. |
| Closeout & lifecycle | `project` table has no lifecycle/status column (`domain.rs:149-159`, `Project` struct/TS type); no retrospective template/record; notes have Research templates (Research/Reading/Idea/Meeting). Decision log exists (Plan). | No lifecycle state/transition enforcement/history, no closeout view, no retrospective note creation. |
| Shell integration | `workspace.rs` whitelist; `ArtifactSurface`, `Inspector`, `CommandPalette`; `open_artifact_in_new_window` defaults to `plan`; `core/search.rs` rebuilds project/task/note/research_source/file_ref rows. | Deliver mostly stays in-studio; snapshots/packages are not workspace tabs (no shell tab needed); search index may gain nothing new except project lifecycle shown in project surfaces. |
| Schema / process | `persistence.rs`: `LATEST_SCHEMA_VERSION = 15`; migrations 0001–0015; safety copy before upgrade. | Next free migration number **0017** if Operate takes 0016 first; re-check on disk at build. |
| Tests baseline | E9 checkpoint: cargo 395 passed / 0 failed / 1 ignored; cargo check clean; Vitest 47 files / 475 passed; build PASS; tsc clean. | Not re-run for this plan. |

---

## 4. Feature decisions

Values: **Keep**, **Change**, **Drop**, **Ask owner** (question # in §11).

| # | Feature | Decision | Reason / scope |
|---|---|---|---|
| D1 | Project snapshots (portable archive of data + files at a milestone) | **Change** | Plain folder bundle format v1 (§5): `manifest.json` + `data.json` + `files/` copies of project files. Snapshot form: title, optional milestone, destination folder; records in `project_snapshot`. No overwrite; collision-free folder; verify byte counts; never modifies project files. |
| D2 | Duplicate and large-file review | **Keep (read-only + Trash)** | Scan via `files::scan_project`; exact duplicates grouped by size then byte-for-byte comparison (streaming, no new hash crate); large files ≥ 10 MiB listed; registered `file_ref`s offer **Move to Trash** (two-step confirm, existing Trash command); unregistered files show a Finder hint only. Never automatic cleanup. |
| D3 | Export wizard (manifest) | **Keep** | Choose record groups and files; write bundle with manifest listing group counts, file list (path, size, mtime), app/schema version, created time; collision-free subfolder in the chosen destination; missing files listed in the manifest with a notice; total size cap 256 MiB. |
| D4 | Import wizard (preview + map) | **Change** | Preview a bundle folder: validate format/version, show project name, groups/counts, file list, missing count; map to a **new project** (name + existing empty root folder) with optional group/file include; new ids for all records; references remapped; files copied create-new and verified; DB transaction + file cleanup on failure. No merge into an existing project in v1 (Q2). |
| D5 | Progress and status reports | **Keep** | Deliver → Reports: **Status report** (current health, counts, overdue/blocked, next milestones, overdue follow-ups if present, delivery packages, recent decisions) and **Progress report** (adds period metrics: time entries, tasks due/completed in range, decisions in range). Preview + export as Markdown or standalone HTML (print CSS) via `export_text_file`; **Save as note** writes an ordinary Markdown note. |
| D6 | Portfolio export | **Keep** | Select live projects; export a Markdown/HTML summary (name, lifecycle, health status/flags, task counts, next milestone, tracked time) with no unrelated content (no notes/containers text). |
| D7 | Delivery center | **Keep** | `delivery_package` (title, notes, status `draft` → `reviewed` → `exported`, reviewed/exported timestamps, export path) + `delivery_item` (container/note/file_ref/decision/meeting/dataset item, label snapshot, order). Review checklist runs before review/export (live item, file present/readable, size); review requires all items OK (or missing items removed); export writes a package folder (manifest + handoff.md + `files/` copies, collision-free) and marks the package exported. |
| D8 | Security & recovery | **Keep** | Deliver → Recovery tab: encrypted **backup export/validate/restore** using existing commands (two-step restore confirm preserved); **restore drills** record `validate_cache_backup` results in `restore_drill` (history list, no live DB change); **Trash management** (containers via app Trash list/restore, deleted notes/sources, deleted projects; legacy/unrecoverable shown with reason; no purge); **privacy controls** panel showing data locations, external connections/ports, AI status (Build chat), and telemetry status ("none") with the real controls that exist (disable AI chat / clear AI key; open Build AI settings is not needed). No fake toggles. |
| D9 | Closeout and lifecycle | **Change** | Migration adds `project.lifecycle` (`idea|active|paused|done|archived`, default `active`) + `project_lifecycle_event`. Pure transition map (Q4): `idea→active|archived`; `active→paused|done|archived`; `paused→active|done|archived`; `done→active|archived`; `archived→active`. Same-state/other transitions refused with Validation. Closeout view: lifecycle selector with confirm + optional note, unresolved tasks list (open/overdue with open buttons), final deliverables (reviewed/exported delivery packages), retrospective note creation (Markdown note starter) and link, archive explanation (files stay in place; archive is a label only; no automatic moves/deletes), snapshot shortcut. |
| D10 | Retrospective record | **Keep (as note)** | Retrospective is an ordinary Markdown note (`notes/…-retrospective.md`) created from a starter (Outcomes / What went well / What to improve / Estimate notes / Template ideas); `project_closeout` row links the note to the project; ideas stay in the note (no automatic template change). |
| D11 | Duplicate cleanup | **Drop automatic cleanup** | Review only; explicit Move to Trash for registered files only; unregistered files are never touched by the app. |
| D12 | Zip/tar/PDF/PNG generation | **Drop** | No new dependency; bundles are folders; HTML/Markdown/SVG + print dialog only. |

---

## 5. Format, dependency, and locality split

### No change to existing file formats

- Markdown notes, slide outlines, CSV containers, canvas JSON, and `.canvas`
  files are untouched. Deliver never writes into project files except (a) the
  explicit Trash move of a registered file through the existing file service
  and (b) creating a new retrospective/analysis note file (new file only,
  collision-free) — both file-first, never overwriting.
- Reports and portfolio exports are derived Markdown/HTML output files in a
  chosen destination folder (never project files).
- Snapshots/exports are new **folder bundles** with a new documented format
  (`ngw-bundle`, version 1). They are outputs, not formats of editable
  containers; a bundle contains exact copies of project file bytes plus a
  JSON manifest/data snapshot. The source project is never changed.

### Bundle format v1 (proposed — Q1)

```
<destination>/<project-slug>-<snapshot|export>-<YYYYMMDD-HHMMSS>[-n]/
  manifest.json   { "format": "ngw-bundle", "format_version": 1,
                    "kind": "snapshot"|"export",
                    "created_at": <ms>, "app_version": "0.1.0",
                    "schema_version": 17,
                    "project": { "id": "...", "name": "...", ... },
                    "milestone": { ... } | null,
                    "counts": { "tasks": 12, "notes": 3, ... },
                    "groups": ["project","phases",...],
                    "files": [ { "path": "notes/a.md", "size_bytes": 120,
                                 "mtime": 0, "missing": false } ] }
  data.json       { "<group>": [ { ...record rows with original ids... } ] }
  files/<relative_path>  exact bytes of project files
```

- `manifest.json` and `data.json` are UTF-8 JSON with a 8 MiB cap each; the
  whole bundle has a 256 MiB cap (refused with the actual size). Paths are
  relative POSIX paths validated against traversal; hidden files and symlinks
  are skipped (same rule as `files::scan_project`). File entries for missing
  files carry `missing: true` and no copy; export shows a notice.
- Record groups in v1: `project`, `phases`, `milestones`, `tasks`,
  `task_dependencies`, `notes` (metadata), `containers` (metadata),
  `decisions`, `artifact_links`, `research_sources`, `saved_views`, `rules` +
  `rule_actions`, and — when the Operate tables exist — `meetings` (+
  participants/agenda/actions), `contacts`, `communication_log`,
  `follow_ups`, `review_packets` (+ items), `time_blocks`, `datasets`
  (+ fields/forms), `metric_definitions`. Excluded: drafts, snapshots/backups,
  app Trash, recents/pins, activity, AI chat/audit, build repo links/commands
  (external absolute paths), window sessions, settings, search indexes.
- Import accepts `format_version == 1` only; a newer/unknown version is
  refused with a clear message (no silent partial import). Missing optional
  groups import as empty; IDs are remapped with an old→new map per table;
  `artifact_link` endpoints and foreign references (`parent_task_id`,
  `milestone_id`, `phase_id`, `minutes_note_id`, `reading_note_id`,
  `container_id`, `meeting_id`, `contact_id`, `dataset_id`, `packet_id`,
  `rule_id`, etc.) are remapped; a dangling reference is skipped with a
  counted warning.

### DB schema change (not a file-format change)

One additive migration, **`0017_deliver_studio.sql`** (expected number after
Operate's 0016; re-check on disk at build), `LATEST_SCHEMA_VERSION` 16 → 17
(or the current +1 if Operate has not landed yet — re-checked at build time).
Safety copy runs before upgrading. Existing rows are untouched;
`project.lifecycle` defaults to `active` for existing projects.

```sql
ALTER TABLE project ADD COLUMN lifecycle TEXT NOT NULL DEFAULT 'active'
  CHECK (lifecycle IN ('idea','active','paused','done','archived'));

CREATE TABLE project_lifecycle_event (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  from_state TEXT NOT NULL
    CHECK (from_state IN ('idea','active','paused','done','archived')),
  to_state TEXT NOT NULL
    CHECK (to_state IN ('idea','active','paused','done','archived')),
  note TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_lifecycle_event_project ON project_lifecycle_event(project_id, created_at);

CREATE TABLE project_snapshot (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  milestone_id TEXT REFERENCES milestone(id),
  title TEXT NOT NULL,
  destination_path TEXT NOT NULL,
  format_version INTEGER NOT NULL DEFAULT 1,
  record_counts_json TEXT NOT NULL DEFAULT '{}',
  file_count INTEGER NOT NULL DEFAULT 0,
  total_bytes INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_project_snapshot_project ON project_snapshot(project_id, created_at);

CREATE TABLE delivery_package (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  title TEXT NOT NULL,
  notes TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'draft'
    CHECK (status IN ('draft','reviewed','exported')),
  reviewed_at INTEGER,
  exported_at INTEGER,
  export_path TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_delivery_package_project ON delivery_package(project_id);

CREATE TABLE delivery_item (
  id TEXT PRIMARY KEY,
  package_id TEXT NOT NULL REFERENCES delivery_package(id),
  entity_type TEXT NOT NULL,     -- container | note | file_ref | decision | meeting | dataset
  entity_id TEXT NOT NULL,
  label TEXT NOT NULL DEFAULT '',
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_delivery_item_package ON delivery_item(package_id);

CREATE TABLE restore_drill (
  id TEXT PRIMARY KEY,
  backup_path TEXT NOT NULL,
  schema_version INTEGER NOT NULL,
  integrity_ok INTEGER NOT NULL DEFAULT 1,
  project_count INTEGER NOT NULL,
  task_count INTEGER NOT NULL,
  note_count INTEGER NOT NULL,
  notes TEXT NOT NULL DEFAULT '',
  performed_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE project_closeout (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL UNIQUE REFERENCES project(id),
  retrospective_note_id TEXT REFERENCES note(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0
);
```

### Needs a new dependency

**None.** Byte comparison streams existing file bytes; HTML/Markdown/SVG
builders are pure TypeScript; bundle JSON uses existing `serde_json`; bundle
file copies use existing `files.rs` helpers. Zipless folder bundles keep the
dependency inventory unchanged.

### Outside the local app

No external target is contacted. Viewing exported HTML/SVG in a browser or
Preview, printing via the OS dialog, and Finder cleanup of unregistered files
are explicit user actions outside the app.

---

## 6. Feature specifications

Conventions: typed `AppError` kinds via `errorMessage()`; mutations emit
`workspace-changed`; active-project gate ("Select a project…") like other
studios except portfolio/project-restore lists (global); labelled controls;
status shown with shape + text; every destructive or overwriting action has a
confirm or is refused; all limits show the actual value.

### 6.1 Project snapshots (D1)

- **User sees:** Deliver → **Files** tab, **Snapshots** section: list
  (title, project snapshot time, milestone name, files/bytes, destination
  path) + create form (title, optional milestone select, destination folder
  path) + **Create snapshot**. After create: notice with the destination
  folder; list refreshes with the new row. Delete is a list-only hide? No:
  snapshot records are immutable (no delete; removing files is the user's
  Finder action; a missing destination folder is shown as "Folder missing" on
  the row).
- **Behavior:** title 1–160 chars; destination required; the app creates the
  collision-free bundle folder under it and writes manifest/data/files. All
  live rows of the §5 record groups + all files from `files::scan_project`
  (hidden/symlink skipped) are included. If a referenced record file is
  missing on disk, the manifest marks `missing: true`, the copy is skipped,
  and a notice reports the count. The snapshot row is inserted only after the
  folder is complete; on any write failure the partially written folder is
  removed and the command returns a typed error. No source file changes; no
  overwrite.
- **Stored:** `project_snapshot`; bundle folder in the chosen destination.
- **Edges:** destination is inside the project folder? Allowed but warned
  (scan skips the new folder only for later snapshots; creating a snapshot
  inside the project adds files to the project — UI warns "Destination is
  inside the project folder; snapshot files will appear in the project." and
  requires confirm); permission errors → Io message with path; empty project
  exports a valid bundle with zero records/files; >256 MiB refused.

### 6.2 Export wizard and import wizard (D3–D4)

- **User sees (export):** **Export project** section: choose groups (checkbox
  list with counts; all on by default), choose files (all scanned files listed
  with size; default all), destination folder; **Preview manifest** shows
  counts, selected file count/bytes, missing count and warnings; **Export
  bundle** writes the bundle and reports the folder. Report/package exports
  reuse the same `export_text_file` helper.
- **User sees (import):** **Import bundle** section: bundle folder path →
  **Preview**: reads `manifest.json`/`data.json`, shows format/version check,
  project name, created time, app version, group counts, file count/bytes,
  missing count, and any ignored groups; mapping form: new project name
  (prefilled from bundle), project root folder (must exist and be empty —
  non-empty folders are refused with a clear message), group checkboxes for
  optional groups, include-files checkbox; **Import** runs the confirmed
  import and returns the new project (opens its project tab).
- **Behavior:** export writes the folder with `create_new` semantics (fails
  if the chosen bundle name exists; collision suffix `-2`…), copies files with
  `files::copy_file_new_verified`, verifies byte counts, and rolls back the
  folder on failure (`Io`/`Validation`). No project mutation; no file
  overwrite. Import validates strict manifest fields (`format`, version,
  `project.name`), bounds all JSON and file sizes, rejects paths with `..` or
  absolute paths or NUL, and copies files into the empty root with
  create-new; then one DB transaction inserts the project (lifecycle from the
  bundle if valid, else `active`) + remapped records + snapshot-of-original
  metadata? (import does not create a `project_snapshot` row; it is a new
  project). On any DB error the inserted rows roll back and copied files are
  deleted. Source bundle is read-only (`fs::read` only). A second import into
  a non-empty folder is refused.
- **Stored:** bundle folders only; optional export history is not stored in
  v1 (snapshots are stored in `project_snapshot`).
- **Edges:** unknown format/version → Validation naming the version; damaged
  JSON → Validation with file name; missing manifest → Validation; bundle
  with zero records/files still imports an empty project; duplicate
  names/ids in `data.json` are rejected (Validation); import of a bundle with
  a `project.root_path` is ignored in favor of the chosen folder; lifecycle
  events are not imported as history (the import records one `imported`
  event? no: lifecycle history starts fresh with the imported state).

### 6.3 Duplicate and large-file review (D2)

- **User sees:** **Files** tab, **Duplicate and large files** section:
  **Scan** button; result: duplicate groups (size, file count, each path +
  registered Trash button if it is a live `file_ref`); large files table
  (path, size, mtime, Trash button when registered); summary counts; truncated
  notice when caps hit. No delete happens from a scan itself.
- **Behavior:** scan uses `files::scan_project` (cap 5,000 files with a
  truncated notice; scan errors are typed). Duplicate grouping: files with
  equal size > 0, verified byte-for-byte in chunks (pure helper with
  injectable reader so tests do not need huge files); groups of ≥ 2 are
  listed. Large threshold constant `LARGE_FILE_BYTES = 10 * 1024 * 1024`.
  Registered Trash action arms a two-step confirm and calls the existing
  `trash_file` command (moves to `~/.Trash`, soft-deletes the `file_ref`).
  Unregistered files show "Not registered; remove it in Finder if you no
  longer need it." Nothing is moved automatically.
- **Stored:** nothing new (reads `file_ref` + scan result).
- **Edges:** unreadable file during comparison → skipped and counted as
  "could not compare" (no false duplicate); hidden/symlink files skipped as
  the scan already does; empty project → empty state.

### 6.4 Progress/status reports and portfolio export (D5–D6)

- **User sees:** **Reports** tab: report form (mode Status/Progress; for
  Progress: from/to local dates, default last 7 days; include checkboxes for
  sections: summary, tasks, milestones, time, decisions, containers, delivery
  packages); **Preview** shows rendered report (as escaped preformatted text
  or sanitized HTML from the pure builder); **Export Markdown** / **Export
  HTML** choose a destination folder; **Save as note** creates a Markdown note
  in the active project (collision-free) and opens it; portfolio section:
  project checkboxes (live projects; none → button disabled), **Export
  Markdown/HTML** summary. Export results show the written path.
- **Behavior:** pure TS builders take plain data objects (tasks, milestones,
  time report, decisions, containers, packages, health, visible follow-ups if
  available) and return Markdown and standalone HTML. HTML escapes all text
  (no raw HTML injection), embeds print CSS (`@media print` hides chrome, no
  scripts, no remote URLs/images). Progress report period: time entries whose
  start/end overlaps the range summed via the existing report model; tasks
  counted by status and due date in range; decisions by `decided_at` in
  range; status report is the current snapshot (no range). Portfolio export
  includes only selected projects and only summary fields (no notes text,
  no container contents, no file lists). `export_text_file` writes to the
  chosen folder with collision-free name, create-new, ≤ 8 MiB, no
  overwrite; failure leaves no partial file. **Save as note** writes a file
  under `notes/` via the note service rules (file first, row second, cleanup
  on failure) and marks the note as project content.
- **Stored:** exported files / one Markdown note; no report tables.
- **Edges:** empty project → report with zero counts and a valid empty
  section; date range inverted → Validation; range > 366 days refused; no
  project selected in portfolio → Validation; project with missing root →
  time/health data still computed from DB (no file reads) and report still
  exports.

### 6.5 Delivery center (D7)

- **User sees:** **Delivery** tab: packages list (title, status badge,
  item count, updated, open); create form (title, notes); package detail:
  item picker over containers, notes, registered files, decisions, meetings
  (when present), datasets (when present) with add; items list with resolved
  labels, position up/down, remove; **Check** runs the review checklist and
  shows per-item results (live, file present/readable, size) and missing
  problems; **Mark reviewed** (enabled only when the checklist passes),
  **Export package** (destination folder), **Back to draft** when editing
  after review; delete package (two-step confirm, soft-delete).
- **Behavior:** title 1–160 chars, notes ≤ 4,000 chars; items unique per
  `type:id`, capped 200; label snapshot resolved at add time; status machine
  `draft → reviewed → exported`, `reviewed → draft`, `exported → draft` only
  by an explicit edit (adding/removing items resets to draft with a notice);
  checklist resolves item live state and, for file-backed items
  (container/note/file_ref/dataset→container), stats the file under the
  project root and checks size ≤ 64 MiB per file and readability; missing
  items block review/export with their paths. Export writes a collision-free
  package folder: `manifest.json` (package + item list with type/id/label/
  path/size/mtime, project name, created_at, app version), `handoff.md`
  (human-readable title, notes, grouped item list, file paths), and
  `files/<relative_path>` copies (create-new, byte-verified); total cap
  256 MiB; failure removes the partial folder; never overwrites; records
  `exported_at`/`export_path`. Source files untouched.
- **Stored:** `delivery_package`, `delivery_item`; exported package folder.
- **Edges:** item target trashed/deleted before review → shown missing and
  blocks until removed; file exceeding 64 MiB → checklist problem; export
  with no items refused? (Allowed? A package with zero items is refused with
  "Add at least one item."); package of a deleted project is hidden; a
  decision/meeting item has no file to copy and appears only in the manifest
  and handoff.

### 6.6 Security and recovery (D8)

- **User sees:** **Recovery** tab with four sections:
  1. **Encrypted backup**: destination path → Export; backup file path →
     Validate (shows schema version, integrity, project/task/note counts) →
     Restore (two-step confirm; warning that the live cache is replaced);
     message region (existing behaviour; same commands as Sidebar).
  2. **Restore drill**: backup file path + optional notes → **Run drill**
     validates the backup with the cache key, inserts a `restore_drill` row,
     shows the result; history list (time, path, schema, counts, integrity,
     notes). A drill never changes the live database.
  3. **Trash**: grouped lists — Trashed containers (active project or all
     projects when none active; shows title, kind, original path, trash time,
     legacy/unrecoverable reason, Restore), Deleted notes (title/path/
     Restore), Deleted sources (title/Restore), Deleted projects (name/
     Restore). Every Restore calls the existing command and refreshes; no
     permanent delete/empty action; legacy rows show why Restore is disabled.
  4. **Privacy controls**: read-only status rows — Database: cache path (from
     the app data dir, no key/path of the keychain), Project folders: roots
     of live projects, External connections: integration ports with their
     status (none connected), AI: Build AI chat enabled/disabled + provider
     host (if configured) + whether a key is stored, Telemetry: "Off — the
     app sends no telemetry and has no analytics code". Real controls only:
     **Disable AI chat** (calls existing `set_ai_config(false, base_url,
     model)`) and **Clear AI key** (existing `clear_ai_api_key`) when
     applicable; a note that AI settings live in Build. No invented toggles.
- **Behavior:** `run_restore_drill` uses `backup::validate_backup` with the
  cache key (wrong key/corrupt file → typed error, no row); notes ≤ 500
  chars; path ≤ 1,024 chars; history newest first. Trash lists are read-only
  projections of existing restore commands; container restore uses app Trash
  semantics (collision-free, metadata-only when bytes missing, legacy
  unrecoverable). Privacy data comes from a new `get_privacy_status` command
  (app data dir via Tauri path, `integrations` port list, `build_ai` config +
  key presence); it never returns key material.
- **Stored:** `restore_drill`; settings untouched except via existing AI
  commands.
- **Edges:** backup from a different key → Validation ("wrong key or corrupt
  backup"); deleted project restore does not recreate its folder (existing
  behaviour reported); restore while another window has unsaved state is the
  existing behaviour (warning text; no new guard); no Trash bytes are deleted
  by drills or lists.

### 6.7 Closeout and lifecycle (D9–D10)

- **User sees:** **Closeout** tab for the active project: lifecycle card
  (current state badge, transition select limited to allowed next states,
  optional note, **Change state** with confirm; history list of transitions);
  **Unresolved tasks** list (open/overdue tasks with due date, priority, open
  button; count summary); **Final deliverables** (delivery packages with
  status and open button; hint to create one when none); **Retrospective**
  (create note button when none, open button when linked, note missing state);
  **Archive choices** explanation (files stay in the project folder; archive
  changes the lifecycle label only; create a snapshot first if desired;
  button to the Files tab); **Create snapshot** shortcut (prefills title and
  opens the Files tab? or directly creates with default title after
  confirmation — simplest: switch to Files tab and focus the form).
- **Behavior:** `Project` gains `lifecycle`; transition map is pure and
  enforced in the service (Validation for disallowed/same-state); transition
  updates `project.lifecycle`, `updated_at`, `revision` and inserts
  `project_lifecycle_event` in one transaction; note trimmed ≤ 500 chars.
  `create_retrospective` creates a Markdown note via the note service
  (`notes/<slug>-retrospective.md`, starter headings from D10), inserts or
  updates `project_closeout`, and links it; opening the retrospective opens
  the note tab. Existing project commands keep working (lifecycle defaults
  `active`); `create_project` sets `active`; project tabs/Inspector may show
  the lifecycle label (small shared edit). Closeout reads tasks, packages,
  and the closeout row; no writes happen except lifecycle/retrospective.
- **Stored:** `project.lifecycle`, `project_lifecycle_event`,
  `project_closeout`, retrospective Markdown note.
- **Edges:** project already archived → only `active` shown as allowed;
  retrospective file missing → "File missing" with open note problem route
  and a Create-file option in the note editor (existing); deleting the
  retrospective note leaves the link showing missing; a disallowed
  transition returns Validation listing allowed states.

---

## 7. Architecture

Layering unchanged: commands → services → repositories → DB; `files.rs` is the
project-file door; bundle folders are external user-chosen paths read/written
by the deliver service (like existing backup/export code) while every project
file copy/stat goes through `files.rs`; no studio-to-studio imports in the
frontend; `core-api/client.ts` the only `invoke`; plain CSS tokens only; one
additive migration.

### Frontend (new unless marked shared)

| File | Contents |
|---|---|
| `src/studios/deliver/index.tsx` (replace) | Tab shell: Files / Reports / Delivery / Recovery / Closeout; portfolio and deleted-project lists work with or without an active project; gate message for project-scoped tabs. |
| `src/studios/deliver/FileManagementView.tsx` | Snapshots list/create; duplicate/large-file review + registered Trash; export wizard (groups/files/destination/preview); import wizard (preview/map/import). |
| `src/studios/deliver/ReportsView.tsx` | Status/progress report form, preview, Markdown/HTML export, save as note; portfolio export. |
| `src/studios/deliver/DeliveryCenterView.tsx` | Packages list/create/detail, item picker, review checklist, export, statuses. |
| `src/studios/deliver/RecoveryView.tsx` | Encrypted backup panel (existing commands), restore drills, Trash management, privacy controls. |
| `src/studios/deliver/CloseoutView.tsx` | Lifecycle card/transitions/history, unresolved tasks, final deliverables, retrospective, archive info. |
| `src/studios/deliver/deliver-format.ts` (+ `.test.ts`) | Pure labels/status/validation mirrors, bundle folder naming, report Markdown/HTML builder (escaping, print CSS), portfolio summary builder, duplicate/large formatting, size/time formatting, item label helpers. |
| `src/studios/deliver/deliver-report.test.ts` | Report/HTML escaping/caps/portfolio tests. |
| `src/studios/deliver/deliver.css` | Token-only studio styles (imported by `index.tsx`). |
| `src/core-api/types.ts` *(shared, append)* | `Project.lifecycle`, `ProjectLifecycleEvent`, `ProjectSnapshot`, `BundlePreview`, `BundleGroupInfo`, `DuplicateReview`, `DeliveryPackage`, `DeliveryItem`, `DeliveryChecklistItem`, `RestoreDrill`, `PrivacyStatus`, report DTOs. |
| `src/shell/Project lifecycle display` *(optional small shared edit)* | Project tab/Inspector may show the lifecycle label; no studio imports. |

### Backend

| File | Contents |
|---|---|
| `src-tauri/src/core/deliver.rs` *(new, pure)* | Constants/limits; lifecycle transition map + label helpers; bundle manifest/data serde structs + validation rules; bundle/snapshot/package folder naming; duplicate grouping + chunked byte comparison (injectable reader); large-file classification; report data structs? (report HTML/MD builders are TS); package item type validation; path validation for bundle entries. No I/O. |
| `src-tauri/src/core/deliver_service.rs` *(new service)* | Snapshot create/list; export bundle (record group dump from repositories, file copies via `files.rs`); import preview + confirm (bundle read/validate, new project + remapped inserts, copy files, rollback/cleanup); duplicate/large review (via `files::scan_project` + registered refs); delivery packages CRUD/checklist/export; restore drills; trash listing aggregation (existing services); privacy status (app data path passed by command layer, ports, AI config/key presence); lifecycle transitions + closeout/retrospective note creation. Owns external bundle folder I/O and delegates all project file access to `files.rs`. |
| `src-tauri/src/core/repositories.rs` *(shared, append)* | Project lifecycle update + `map_project`/insert column; lifecycle events; `project_snapshot`; `delivery_package`/`delivery_item` CRUD/status; `restore_drill`; `project_closeout`; export helpers to read all live rows for bundle groups (or direct queries in service). |
| `src-tauri/src/core/domain.rs` *(shared)* | `Project.lifecycle` field + validation; `Project::new` sets `active`. |
| `src-tauri/src/core/files.rs` *(shared, append)* | `export_text_file(dest_dir, file_name, content, max_bytes)` collision-free create-new export (temp/create_new with cleanup); `copy_under_root_to_dest(root, relative, dest_path)` or reuse `copy_file_new_verified` + `resolve_under_root`; no new project-file writes beyond existing helpers. |
| `src-tauri/src/core/persistence.rs` *(shared, 2 lines)* | Include `0017_deliver_studio.sql`; bump `LATEST_SCHEMA_VERSION` (re-checked). |
| `src-tauri/src/core/mod.rs` *(shared)* | `pub mod deliver; pub mod deliver_service;`. |
| `src-tauri/src/commands/mod.rs` *(shared, append section)* | Thin adapters for commands below; mutations emit `workspace-changed`; `get_privacy_status` uses the app handle to obtain the app data dir (never the key). |
| `src-tauri/src/lib.rs` *(shared)* | Register new commands. |
| `src-tauri/migrations/0017_deliver_studio.sql` *(new)* | §5 schema; number re-checked at build. |
| `src-tauri/src/core/search.rs` *(shared, optional)* | No new entity search needed; project lifecycle is shown via project surfaces. |

### Commands

- Snapshots/bundles: `create_project_snapshot`, `list_project_snapshots`,
  `preview_project_export`, `export_project_bundle`,
  `preview_import_bundle`, `import_bundle_as_project`.
- Files review: `review_project_files`.
- Reports: `export_text_file` (generic: dest folder, file name, content ≤
  8 MiB; used by reports/portfolio), `save_report_as_note`.
- Delivery center: `create_delivery_package`, `list_delivery_packages`,
  `get_delivery_package`, `update_delivery_package`,
  `delete_delivery_package`, `add_delivery_item`, `remove_delivery_item`,
  `move_delivery_item`, `check_delivery_package`, `mark_package_reviewed`,
  `export_delivery_package`.
- Recovery: `run_restore_drill`, `list_restore_drills`,
  `list_deliver_trash`, `get_privacy_status`.
  (Backup export/validate/restore and Trash/Research/project restore use the
  existing commands.)
- Closeout: `set_project_lifecycle`, `list_project_lifecycle_events`,
  `get_project_closeout`, `create_retrospective_note`.

### Storage paths

- Bundles (snapshots/exports/packages) and reports: chosen destination folders
  only, created collision-free with create-new; never inside app data or
  project roots by default (a destination inside the project folder is
  allowed with a warning for snapshots/exports and refused for packages).
- Restore drill rows in DB (`restore_drill`).
- Retrospective note: `<project>/notes/<slug>-retrospective.md` via note
  file/row conventions.
- No new app-data folders.

### Safety, compatibility, recovery

- All DB mutations run under the existing `DbState` mutex. Snapshot/export/
  package folders are staged with create-new names and verified; any failure
  removes partial output and returns a typed error. Import writes files only
  into a verified empty root and deletes them if the DB transaction fails.
- Lifecycle changes are validated transitions in one transaction with an
  event row; no existing project mutation path breaks (default `active`).
- No existing file format or existing table shape changes except the additive
  `project.lifecycle` column (default applied to existing rows). Migration
  has the standard safety copy; tests prove v16→v17 keeps data and that the
  lifecycle CHECK applies.

---

## 8. Slices in build order

Each slice: plan entry in `progress.md` before code → tests first → code →
four gates (`cargo test --no-fail-fast`, `cargo check --all-targets`,
`npx vitest run`, `npm run build` from `NgWorkbench/`) → real-numbers
checkpoint → `docs/DELIVER-USAGE.md` update → one independent audit round
when the slice is accepted (owner may group audit rounds).

| Slice | Content | Tests / acceptance |
|---|---|---|
| **D1** | Migration `0017_deliver_studio.sql` (§5), `LATEST_SCHEMA_VERSION` bump, persistence v16→v17 test + fresh table list; pure `core/deliver.rs` (validation, lifecycle map, bundle structs/checks, duplicate grouping/compare, naming/caps); `Project.lifecycle` in domain/repositories/TS type; repositories additions; `files.rs` `export_text_file`; bundle snapshot/export/import service + commands; `tests/deliver.rs` + persistence test. | Rust: lifecycle transitions/refusals; bundle manifest/data serialize/validate; snapshot create/list/collision/no-overwrite/missing file notice/rollback; export groups; import preview + remap + import into empty root + cleanup on failure/non-empty refusal/unknown version; duplicate grouping incl. equal-size different-content, large threshold, caps; export_text collision/overwrite/cap; migration keeps rows. |
| **D2** | Deliver shell `index.tsx` (tabs + gates) + `deliver.css`; `deliver-format.ts` + tests; `FileManagementView.tsx` (snapshots, duplicate/large review + registered Trash, export wizard, import wizard); `core-api/types.ts` DTOs; `docs/DELIVER-USAGE.md` skeleton. | Vitest format tests; typecheck/build; owner click-through snapshot → open bundle folder; scan duplicates/large; export preview/export; import preview into an empty folder → new project opens. |
| **D3** | Reports: pure report/portfolio Markdown + HTML builders (`deliver-format.ts` or `deliver-report.ts`) + tests; `ReportsView.tsx`; `save_report_as_note` + export commands wired; CSS. | Vitest: HTML escaping, print CSS, no script/remote refs, status/progress sections, range/validation, portfolio exclusion; Rust: save note creates file+row, cleanup on failure; owner click-through preview/export/note. |
| **D4** | Delivery center: package/item repositories + service + commands + tests; `DeliveryCenterView.tsx`; checklist; export bundle (manifest/handoff/files); status machine; CSS. | Rust: CRUD/unique item/limits; checklist with live/missing/oversized; status transitions; export writes manifest/handoff/files with byte verify; rollback; delete/reset to draft; owner click-through create → check → review → export → open folder. |
| **D5** | Recovery: `restore_drill` service/commands + tests; `RecoveryView.tsx` (backup panel using existing commands, drills, Trash aggregation, privacy status); `get_privacy_status` command tests (ports/AI/paths, no key material); CSS. | Rust: drill validate success/wrong-key/no row on error; trash aggregation lists containers/notes/sources/projects with restore-capable flags; privacy status excludes secrets; owner click-through. |
| **D6** | Closeout: lifecycle service/commands + events + tests; `project_closeout` + retrospective note service/commands + tests; `CloseoutView.tsx`; CSS. | Rust: allowed/disallowed transitions + event rows; retrospective note file+row + link; closeout read; owner click-through change state, create/open retrospective, unresolved list, deliverables. |
| **D7** | Final pass: `docs/DELIVER-USAGE.md` complete (safety, limits, bundle format summary, lifecycle map); full four gates; one independent audit round; fix worthwhile findings; append remediation checkpoint. | All gates green; audit findings addressed or recorded; owner acceptance checks listed. |

Note: D1 touches `Project` (adding `lifecycle`), which changes struct literals
in existing tests/fixtures; update them in the same slice and run the full
suite. If Operate's migration 0016 has not landed yet, Deliver takes the next
free number and the plan header/§5 note is updated at build time.

---

## 9. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Bundle import corrupts data or overwrites files | Import only into a verified empty root; create-new file copies + byte verify; one DB transaction; delete copied files on failure; strict manifest/version validation; path traversal/NUL rejection; tests for every failure point. |
| Bundle format becomes a second editable format | Bundles are declared outputs; import is one-way into a new project; source project untouched; manifest versioned and future versions refused; documentation states outputs-not-formats. |
| Large projects slow or exceed limits | Caps: bundle 256 MiB, JSON 8 MiB, scan 5,000 files, per-file 64 MiB packages, report exports 8 MiB; visible notices with actual values; file copy streams (no whole-file string loading for binary copies). |
| Duplicate comparison memory/time | Group by size first; chunked compare with cap and "could not compare" count; no full-file hashing or loading. |
| Duplicate/large cleanup deletes wrong data | Only registered `file_ref`s can be trashed with a two-step confirm via existing `~/.Trash` move; unregistered files never touched. |
| Lifecycle column breaks existing queries/tests | Additive default `active`; update `Project` struct/TS type and fixture literals in D1; full suite gate; CHECK constraint tested. |
| Reports leak unintended content | Portfolio export includes only summary fields; HTML escapes all text; no scripts/remote refs; project report only active project; preview is escaped text. |
| Restore drills mistaken for restores | Drill only validates and records; restore remains the existing two-step command with its warning; copy states this plainly. |
| Privacy status exposes secrets | Command returns paths/status only; never the DB key or API key; test asserts key material absent. |
| Trash management duplicates studio lists | It reuses the same commands/services; no new delete paths; legacy/unrecoverable rows show reasons; no purge. |
| Migration numbering collides with Operate | Number is re-checked against disk + `persistence.rs` at D1; document the actual number in the checkpoint. |
| Headless session cannot check UI | Every slice names exact `tauri:dev` owner checks; final report states what was not viewed. |

---

## 10. Owner approval gates

- **Stage F has no new gates** (FULL-APP-PLAN §4: "reuses Phase 5 backup
  boundary"), but this plan still needs owner approval before code
  (plan-before-change).
- **Backup boundary:** restore keeps the existing explicit two-step confirm;
  no new key/credential handling; drills use the existing cache key through
  the command layer only.
- **Snapshot/export data exposure:** bundles are plain files in a user-chosen
  folder; the UI states this. Q1/Q3 confirm the format and included groups.
- **Lifecycle transitions:** Q4 must be approved before D6 enforces them.

---

## 11. Open questions for the owner (recommendation each)

| # | Question | Recommendation |
|---|---|---|
| Q1 | Bundle format for snapshots/export: plain folder bundle (`manifest.json` + `data.json` + `files/`) with no new dependency, or add a zip crate (new dependency, needs approval)? | **Plain folder bundle.** No new dependency, readable, easy to verify; users can compress it with Finder if they want. |
| Q2 | Import scope: create a new project only, or also merge into an existing project? | **New project only** (empty root folder). Merging adds map/collision complexity and risks overwriting; can be added later. |
| Q3 | Snapshot/export groups: core records + Operate records + all project files; exclude caches/history/backups/Trash/recents/activity/AI/build-repo links? | **Yes.** Lists the exact groups in §5; excludes non-portable caches and external repo paths. |
| Q4 | Lifecycle transitions: `idea→active/archived`, `active→paused/done/archived`, `paused→active/done/archived`, `done→active/archived`, `archived→active`? | **Approve this map.** It allows reopening and archiving from any active-ish state, never silently jumps from `idea` to `done`, and logs every change. |
| Q5 | Duplicate/large-file cleanup: read-only review + explicit Move to Trash for registered files, or read-only only? | **Review + Move to Trash (two-step confirm) for registered files**; never automatic; unregistered files only get a Finder hint. |
| Q6 | Report formats: Markdown + standalone HTML (with print CSS), plus Save as note? | **Yes.** No PDF generation dependency; printing uses the system print dialog. |
| Q7 | Portfolio export: selected projects only, summary fields only (no notes/containers text)? | **Yes.** Prevents unrelated content leaking into a portfolio summary. |
| Q8 | Delivery package export: copies of file-backed items + `manifest.json` + `handoff.md` in a folder bundle? | **Yes.** Self-contained reviewed package; source files untouched. |
| Q9 | Privacy controls: show real status (DB path, project roots, ports, AI chat state, telemetry off) and offer only real controls (disable AI chat / clear AI key), no fake toggles? | **Yes.** Honest status; no invented switches. |
| Q10 | Retrospective storage: Markdown note file + closeout link, rather than DB text columns? | **Markdown note.** Follows D-011 (file-backed authored content) and opens in the existing note editor. |
| Q11 | Restore drill: validate a backup and record the result, while an actual restore stays the existing explicit two-step action? | **Yes.** Drills never touch the live database; restore stays deliberate. |
| Q12 | Trash management scope: containers (app Trash), research notes/sources, deleted projects; no permanent purge? | **Yes.** Covers existing recoverable Trash; legacy rows show why Restore is disabled; cleanup stays in Finder. |

---

*End of plan. Implementation notes: slices D1–D7 in order; update `progress.md`
plan entry before each slice and real numbers after it; create
`docs/DELIVER-USAGE.md` in D2 and keep it current through D7.*
