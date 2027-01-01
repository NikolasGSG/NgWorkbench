# NgWorkbench — Research Studio Build Plan

Status: **PHASE 2 IMPLEMENTED (2026-12-30, owner approved) — slices R0–R7 built;
automated suites green; `tauri:dev` visual acceptance is an owner check (not run
headlessly).** See `docs/research-studio-progress.md` for per-slice verification.
Scope: `NgWorkbench/src/studios/research/` and new research-owned backend modules.
Out of scope for this session: everything under `NgWorkbench/src/studios/create/`
and `docs/editors-upgrade-plan.md` / `progress.md` (the parallel Create session).
Work log for this session: `docs/research-studio-progress.md`.

---

## 1. Goals, non-goals, outside the local app

### Goals

1. Turn the 10-line Research placeholder (`NgWorkbench/src/studios/research/index.tsx`)
   into the knowledge studio defined in `docs/FULL-APP-PLAN.md` §2.3: notes,
   source library, reading notes, backlinks, reference checks, templates.
2. Make notes real: today a note is a DB row only — creating one writes no file,
   and opening one shows placeholder text. Research notes must be Markdown files
   in the project folder (D-011/D-015), editable in-app, safe against disk changes.
3. Add a research source library (the vision's "save source details, links,
   excerpts, tags, project relevance") with citations, without a new file format.
4. Reuse — never duplicate — the shared platform: artifact graph (D-016), FTS5
   search plumbing, file service, tags tables, workspace tabs/guards, typed errors.
5. Keep the quality bars in §9 of this plan: no silent content loss, mtime
   conflict checks kept, typed errors, keyboard/accessibility, no UI freeze on
   large files.

### Non-goals (this plan)

- Mini-browser / web fetching / web clipping (see §4, O-05 in `docs/DECISIONS.md`).
- AI synthesis or any provider call (D-011: no AI without asking).
- Meeting planner/agenda/action capture — that is Operate (`docs/FULL-APP-PLAN.md`
  §2.5); research only links notes/decisions/tasks.
- Decision-log CRUD duplication — Plan studio already owns it (Stage A slice 4).
- Visual knowledge-graph canvas in v1 (connections list instead; §11 Q9).
- Import formats beyond Markdown text files already in the project folder.

### Outside the local app

Web-page loading/capture, browser-engine choice, and AI are outside the local app
and are **deferred to their own owner-approved port roadmaps** (O-05 browser,
vision Stage 6/7). Research "save a web source" means recording the URL by hand;
the app never fetches it. Opening a note file in the OS default app is the only
external hand-off, mirroring the existing Create container pattern.

---

## 2. Evidence read, and where documents disagree

Read in full before planning: `progress.md`; every file in `docs/`
(ARCHITECTURE, DECISIONS, TRACEABILITY, FULL-APP-PLAN, PHASE-SEQUENCE,
RELOCALIZATION-PLAN, SERVER-OPERATIONS, S1-INSTALL-PLAN, STUDIO-HANDOFF,
TOOLING, EDITOR-USAGE, editors-upgrade-plan); `development_plan.md` (vision
catalogue, esp. §9 "Notes, knowledge, and research" lines 406–436, §21 browser
lines 792–811, §4.6 citations line 264); `NgWorkbench/README.md`; the research
studio, its (absent) tests, and the shared layers listed in §3.

### Document disagreements — newer document wins

| Topic | Older text | Newer text (picked) |
|---|---|---|
| Hosted vs local model | ARCHITECTURE §§2–3, 6–9, 11, 14, 18–20 and STUDIO-HANDOFF §4.5 describe server authority, outbox, sync UI (D-017/D-018) | **D-038 + RELOCALIZATION-PLAN (R2 complete) + FULL-APP-PLAN**: fully local, one SQLCipher DB is authoritative, no sync. Research plans against local-only. |
| `progress.md` status header | Header (2026-12-29 17:43) says relocalization approval pending | Later entries (17:44 onward) + RELOCALIZATION-PLAN header: R2a+R2b complete, Stage A/B done. Later entries win; header is stale. |
| Decision log / meeting notes placement | FULL-APP-PLAN §2.3 lists "decision log, meeting notes" under Research | Plan studio already ships DecisionLog (Stage A slice 4, `src/studios/plan/DecisionLog.tsx`); FULL-APP-PLAN §2.5 puts meetings in Operate. **Picked: decision CRUD stays Plan; meeting planning stays Operate; Research links to both.** (§11 Q8/Q10) |
| Research delivery order | Vision stages put knowledge in Stage 2 and research workbenches in Stage 5 | FULL-APP-PLAN Stage C (after Plan A, Create B). Picked FULL-APP-PLAN; the owner has now commissioned Research planning anyway. |
| Note file editing | ARCHITECTURE §7/P-03: notes are Markdown files; STUDIO-HANDOFF §4.6 same | Code does not honour it yet (§3). Plan closes the gap; no doc change needed. |

---

## 3. Current state and gaps (file evidence)

| Area | Evidence | Gap |
|---|---|---|
| Research studio | `src/studios/research/index.tsx` (10 lines): title + "Implemented in a later phase." Registered in `src/studios/index.ts:15` (order 3). | No views, no state, no tests in `src/studios/research/`. |
| Note entity | DB `note` table (`migrations/0001_initial.sql:102-111`): id, project_id, title, relative_path, timestamps, deleted_at, revision. Pure type + validation `src-tauri/src/core/domain.rs:261-297`; wire mirror `src/core-api/types.ts:202-211`. | No kind/status/body columns (by design — content is the file). |
| Note repositories | `src-tauri/src/core/repositories.rs:353-413`: create/upsert/get/list only. | No update-title, touch-on-save, soft-delete, or restore for notes. |
| Note commands | `src-tauri/src/commands/mod.rs:552-588`: `create_note`, `list_notes`, `get_note`. Comment at :552 admits "metadata only". | No read/save content, no create-file, no rename/delete commands. |
| Creating a note today | Shell project tab form (`src/shell/ArtifactSurface.tsx:209-240`) inserts a row from a free-text path. | **No file is created on disk.** Rows can point at missing files; paths are arbitrary (only `validate_relative_path`, `domain.rs:34-49`). |
| Opening a note today | `ArtifactSurface.tsx:377-394`: title + path + placeholder text. Tab sanitize already knows `note` (`core/workspace.rs:109`); palette lists notes (`shell/CommandPalette.tsx:74-80`); Inspector resolves note titles (`shell/Inspector.tsx:39-40`). | No content view/edit, no dirty guard, no file status (exists/size/mtime). |
| Sources | No table, type, command, or UI anywhere (grep: no `research_source`/`Source` entity). | Entire source library (§2.3) is greenfield. |
| Tags | `tag` + `tagging` tables exist (`0001:140-156`). | Zero repository/command/UI code uses them. |
| Templates (notes) | `template` table exists (`0001:15-23`), unused. Create templates are a Rust constant catalogue (`core/containers.rs` TEMPLATES) — different mechanism. | No note templates. |
| Graph/backlinks | `core/graph.rs`: outgoing/backlinks/broken detection; `target_exists` whitelist includes `note` and `decision_log` (:81, :85), not any source type. Commands `create_link/list_outgoing/list_backlinks/list_broken_links` exist (`commands/mod.rs:720-768`). Inspector shows links for any selection. | Works for notes today; sources need whitelist + title/tab integration (§7). |
| Search | `core/search.rs`: FTS5 metadata only — projects, tasks, notes (title+path, :58-67), file names; rebuild-on-search (`commands/mod.rs:956-966`); Sidebar UI (`Sidebar.tsx:65-77`). | Note **body** is never indexed; sources absent. |
| File IO primitives | `core/files.rs`: `read_text_file`/`write_text_file` (:442-579) — UTF-8, 2 MiB cap, temp+rename, mtime conflict check. `create_file_new` (:336, create_new, no overwrite), `stat_under_root`, `move_to_trash`, `export_copy`. | `write_text_file` **silently recreates a missing target** (:555-556) and checks mtime only. Research save must not inherit silent recreate (§6). |
| Create-studio precedent | `core/create_studio.rs:260-309` read/save content + `ContainerInfo` disk facts; collision-free path creation with file cleanup on DB failure (:69-111). | Pattern to mirror in a research service — not to import (no studio→studio imports, P-02/D-027). |
| Decisions | `decision_log` table + repositories + `create_decision/list_decisions` + Plan `DecisionLog.tsx`. | Already owned by Plan; research integration is linking only. |
| Browser port | `core/integrations.rs:38-43`: browser port registered `disconnected`, engine undecided (O-05). | No capture path exists or is planned here. |
| Schema/process | `core/persistence.rs`: `LATEST_SCHEMA_VERSION = 8`, forward-only migrations with safety copy. | Next migration number is contested: the Create plan reserves 0009–0012 (§6.3 of `docs/editors-upgrade-plan.md`). Research migration must take the next free number at build time (§8). |
| Dirty-tab guard | `src/workspace/context.tsx` `registerEditorGuard` + `src/workspace/close-guard.ts` (E1, in tree). Dialog lives in shell (`App.tsx:73`). | Research editor can register a guard with no new shell wiring beyond the note-tab surface. |
| Tests | Notes touched by `tests/domain.rs`, `tests/repositories.rs`, `tests/workspace.rs`, `tests/graph.rs`, `tests/phase5.rs` (search). No research test files. Baseline last recorded in `progress.md` (2026-12-30): cargo 241 passed/0 failed/1 ignored, vitest 255, build PASS — **not re-run for this plan** (parallel session is editing the tree; Phase 1 runs no checks). | Research needs its own Rust + Vitest suites per slice. |

---

## 4. Feature decisions

Decision values: **Keep** = build as specified · **Change** = build with stated
scope change · **Drop** = not in Research · **Ask owner** = §11 question, recommended
choice given. Sources: FULL-APP-PLAN §2.3, vision catalogue §9 (items 9.1–9.10),
§21 browser items, §4.6 citations.

| # | Feature | Decision | Reason |
|---|---|---|---|
| F1 | Note list + detail (title, path, file status, project) | **Keep (change)** | List exists in shell project tab; Research gets its own list with disk facts (exists/size/mtime) and opens the note editor tab. |
| F2 | Create note (file + row) | **Change** | Today only a row is inserted. New notes create the `.md` file first (collision-free, never overwrite), then the row — mirroring `create_container`. |
| F3 | Edit note content in-app (Markdown source) | **Keep (change)** | Core gap. Source-text editor with dirty guard, Save/Discard/Reload, mtime+size conflict. No preview parser in v1 (§11 Q6 notes the Create-import ban). |
| F4 | Rename note (title; optionally file) | **Keep** | Title rename is a new repository update. File rename in same folder, collision suffix; missing file blocks file rename only. |
| F5 | Delete note | **Change** | No delete exists. Soft-delete row + move file to Trash (existing pattern); restore deferred (§11 Q5). |
| F6 | Linked notes / backlinks per note | **Keep** | Graph commands + Inspector already work; Research surfaces them in the note view and a Links section. |
| F7 | Source library (details, links, excerpts, tags, project relevance) | **Keep (change)** | New `research_source` entity (§6/§7). Excerpts live in an auto-created linked Markdown reading note, not DB text (§11 Q1). |
| F8 | Reading notes vs source distinction (quotation vs own words) | **Keep** | Reading-note starter separates `## Excerpt (source words)` from `## My notes` / `## Summary`. Citation block is generated, never hand-edited into the excerpt. |
| F9 | Citations / bibliography text | **Keep (change)** | Pure-TS citation builder from source fields + copy button; BibTeX copy. No `.bib` file format (§11 Q2). |
| F10 | Tags on notes and sources | **Keep** | Tables exist; add repositories/commands/UI. Tags are global names linked via `tagging` (`entity_type` = `note`/`research_source`). |
| F11 | Knowledge graph view | **Change** | v1 = Connections view (grouped links + counts, click to open, keyboard accessible). Visual SVG graph deferred (§11 Q9). |
| F12 | Reference checks (broken links, missing source details, unlinked decisions) | **Keep** | New read-only checks service + view (§6). Broken links reuse `graph::broken_links`. |
| F13 | Note templates (research/meetings/ideas/bugs/retrospectives) | **Change** | Built-in starter catalogue: Research, Reading, Idea, Meeting. Bugs/retrospectives dropped from Research (Build/Deliver concepts; a plain starter is still just Markdown if owner wants them — §11 Q7). |
| F14 | Full-text search over note bodies + sources | **Keep (change)** | Rust literal search over note files (≤2 MiB, skipped-file count) + source metadata; line-number hits. FTS5 body index deferred (§11 Q4). Global sidebar search gains source metadata only. |
| F15 | Decision log in Research | **Drop (from Research)** | Plan owns CRUD. Research shows decisions read-only in Checks ("unlinked decisions") and can link note↔decision. (§11 Q10) |
| F16 | Meeting notes/planner in Research | **Drop (planning); keep template** | Operate owns meetings. A Meeting starter template is harmless Markdown. (§11 Q7) |
| F17 | Mini-browser, web capture/clipping, downloads | **Drop (defer)** | Outside local app; O-05 engine undecided. Manual URL entry on sources only. (§11 Q3) |
| F18 | AI research synthesis | **Drop** | No AI providers without owner approval (D-011). Source/quotation distinction (F8) is the manual precondition. |
| F19 | Open note in OS default app | **Keep** | Mirrors `open_container_external` precedent; research service implements its own open-command builder (no import from Create-serving Rust). |
| F20 | Drafts/autosave + backup-before-overwrite + version history for notes | **Ask owner** | Quality target requires drafts/backups never overwrite changed files. Recommended: basic conflict-safe save in R2; drafts/backups aligned with Create E3–E5 storage design in R6 once that design lands (§11 Q8). |

---

## 5. Format, dependency, and locality split

### No file-format change

All accepted features above. Specifically:

- Note files stay plain Markdown at their existing `relative_path`. Nothing adds
  frontmatter, markers, or sidecar fields to a note file. Editor view state
  (preview, scroll, find) never serializes.
- Reading notes for sources are ordinary Markdown notes (new files, same format).
- Citations and BibTeX are **derived text copied to the clipboard**, never written
  into project files.
- Tags, links, checks, and search indexes live in the encrypted DB / app data.

### DB schema change (not a file-format change)

One additive migration for sources (number assigned at build time, §8):

```sql
CREATE TABLE research_source (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  title TEXT NOT NULL,
  authors TEXT NOT NULL DEFAULT '',
  year INTEGER,
  source_type TEXT NOT NULL DEFAULT 'other'
    CHECK (source_type IN ('web','book','paper','article','video','other')),
  url TEXT NOT NULL DEFAULT '',
  doi TEXT NOT NULL DEFAULT '',
  publisher TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'to_read'
    CHECK (status IN ('to_read','reading','read')),
  reading_note_id TEXT REFERENCES note(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_research_source_project ON research_source(project_id);
```

Existing files/rows behave as follows: no existing table is altered; all current
notes (including missing-file legacy rows) list and open exactly as before;
safety copy runs before the migration via existing machinery
(`core/persistence.rs:55-60`); tests prove pre-upgrade rows survive.

Wire sample (new entity, after):

```json
{ "id": "018…", "project_id": "018…", "title": "Example Study",
  "authors": "Doe, J.", "year": 2024, "source_type": "paper",
  "url": "https://example.invalid/study", "doi": "10.0000/example.1",
  "publisher": "", "status": "reading", "reading_note_id": "018…",
  "created_at": 0, "updated_at": 0, "deleted_at": null, "revision": 0 }
```

### Needs a format change

**None proposed.** The rejected alternative — YAML frontmatter inside source
`.md` files — is recorded here only so the owner can see what is *not* being
recommended (§11 Q1):

```markdown
--- BEFORE (current note files, unchanged by this plan) ---
# My note
Plain Markdown body.
```

```markdown
--- AFTER (rejected alternative: frontmatter sources) ---
---
title: Example Study
authors: Doe, J.
year: 2024
---
# Excerpt
…
```
Frontmatter would create a second source format, parse-failure modes in every
Markdown consumer, and a downgrade problem for older builds. Sources-as-rows +
reading-note-as-Markdown avoids all three.

New auto-created reading-note starter (new file only; no existing file changes):

```markdown
# Example Study — reading notes

Citation: Doe, J. (2024). Example Study.

## Excerpt (source words)

Paste the excerpt here.

## My notes

## Summary
```

### Needs a new dependency

None. Citation formatting, BibTeX, tag normalization, checks, and literal search
are pure Rust/TypeScript over existing crates (`serde`, `rusqlite` FTS5 already
vendored). A visual graph would stay dependency-free (hand-rolled SVG) if approved.

### Outside the local app

Mini-browser/engine (O-05), web fetch/clip, AI synthesis, collaboration/sync,
meeting scheduling (Operate), VS Code/Spotify (unrelated ports). None accepted.

---

## 6. Feature specifications (accepted features)

Conventions for every spec: errors are typed `AppError` kinds
(Validation/NotFound/Conflict/Io/Db…) via `errorMessage()`; mutations emit
`workspace-changed`; the Research studio shows "Select a project…" when
`activeProjectId` is null (Plan precedent, `plan/index.tsx:74-81`); all controls
are labelled buttons/inputs; status uses shape+text, never colour alone.

### 6.1 Notes library (F1, F2, F4, F5, F19)

- **User sees:** Research → Notes tab: table of the active project's notes
  (title, relative path, file status `On disk`/`Missing`/`Too large`/`Not UTF-8`,
  size, modified, tags). Row actions: Open, Rename, Open in default app, Delete.
  Create form: title (path auto-derived `notes/<slug>.md`, collision-suffixed),
  optional template select (§6.7).
- **Behavior:** create writes the starter file with create-new semantics first,
  then inserts the row in a transaction; DB failure removes the just-created
  file (Create `create_container` precedent). Duplicate titles allowed (no DB
  unique); duplicate *paths* prevented for new notes against live rows + disk.
  Rename-title updates row only; rename-file moves within the same folder to a
  collision-free name and updates `relative_path` in the same transaction;
  missing file blocks file rename with a typed Validation message naming the path.
  Delete: confirm → move file to `~/.Trash` if present (dest path shown) →
  soft-delete row. Missing file: row still soft-deletes, nothing is erased.
- **Stored:** `note` rows (unchanged schema); starter bytes in project folder.
- **Edges:** project root missing → Validation, nothing written; slug empty →
  `untitled`; very long titles validated like containers (max chars constant in
  the pure module). Legacy rows with missing files show `Missing` and remain
  openable to the problem state (§6.2).

### 6.2 Note editor (F3, F20-basic)

- **User sees:** opening a note opens its workspace tab (`entity_type: "note"`,
  already sanitized) showing: title, relative path, dirty marker (`● Unsaved`
  text, not colour alone), Markdown source textarea, status line
  (`Ln C · N words · B bytes · Saved HH:MM` / `Unsaved · draft …` when drafts land),
  buttons Save / Discard changes / Reload from disk / Open in default app.
  Missing/unreadable/oversized file → problem panel with reason + **Create file**
  (only when missing) / Reload / Open-in-default-app hint; Save is disabled and
  the editor never calls the save path with guessed content.
- **Behavior:** load returns content + mtime + size + revision. Save sends
  `expectedMtime` **and** `expectedSize`; the service re-stats under the command
  lock: missing → `Conflict` "missing" (explicit Create-file action writes;
  never silent recreate — this deliberately does *not* reuse
  `write_text_file`'s recreate branch for saves), changed mtime/size → `Conflict`
  with both mtimes/sizes in the message, text stays in the editor, Reload asks
  before discarding. Success: temp-sibling write + rename, then row
  `updated_at`/`revision` bump in one transaction (Create save precedent);
  failed write rolls the bump back. The tab registers the shared dirty guard
  (`registerEditorGuard`) so close/switch/studio-switch ask Save/Discard/Cancel.
- **Stored:** Markdown file bytes; row timestamps/revision. No view state persisted.
- **Edges:** >2 MiB or non-UTF-8 → read refuses with typed message, nothing
  written; save of >2 MiB refused with actual byte count; two windows editing
  the same note → second save conflicts (mtime+size), never overwrites;
  same-mtime+same-size external edit is the documented residual race (§10);
  CRLF in files is preserved on disk (no normalization in v1; stats count lines
  tolerantly).

### 6.3 Tags (F10)

- **User sees:** tag chips on note/source rows; editor/detail pane allows
  add/remove tag (text input + Enter/Add, × per chip). Notes tab filter by tag.
- **Behavior:** tag names trimmed, 1–48 chars, no control chars; matching is
  case-insensitive (service looks up `lower(name)`; first-seen casing kept);
  duplicate add is a no-op notice, not an error. Removing a tag deletes only the
  `tagging` row (soft-delete columns honoured); the `tag` row stays for reuse.
  Tagging does not bump the entity revision.
- **Stored:** existing `tag`/`tagging` tables. No migration.
- **Edges:** empty name → Validation with field name; tag on soft-deleted entity
  → NotFound; untagged entities are first-class (checks flag them, §6.6).

### 6.4 Source library (F7, F8)

- **User sees:** Research → Sources tab: table (title, authors, year, type,
  status, URL host/path text). New-source form: title (required), authors,
  year (optional, 0–9999), type select, URL, DOI, publisher, status select.
  Detail view: editable fields, Save; **Open reading note** button (opens the
  linked note tab); citation box (plain citation + BibTeX, Copy buttons);
  tags (§6.3); Delete.
- **Behavior:** create inserts the row, then creates the reading-note file +
  `note` row (`notes/<source-slug>-reading.md`, starter §5) and links it via
  `reading_note_id` in the same transaction; file-write failure rolls the row
  back. Delete soft-deletes the source row only — the reading note file/row
  stay (stated in the confirm text). URL is stored as text, validated only as
  non-empty-or-empty trimmed text; **never fetched**. Duplicate titles/URLs
  allowed; checks (§6.6) flag sources with no authors/year/URL.
- **Stored:** `research_source` row (§5) + one `note` row/file per source.
- **Edges:** year out of range → Validation naming `year`; unknown type/status
  → Validation; reading-note file missing → detail shows Missing with Open
  route to the note problem panel (Create-file there); project deleted → all
  source commands NotFound.

### 6.5 Citations (F9)

- **User sees:** detail pane shows the generated plain citation and BibTeX,
  live-updating as fields edit (unsaved field edits preview only after Save —
  preview uses the form values, labelled "preview").
- **Behavior:** pure TS builders. Plain: `Authors (Year). Title. Publisher. URL`
  with missing parts omitted cleanly (never `()` or double spaces); no authors →
  title first. BibTeX: `@misc{key, …}` with key `surname+year` slugified
  (`anon` fallback), fields only when present, values escaped for BibTeX.
- **Stored:** nothing (derived). **Edges:** quotes/braces/newlines in fields are
  escaped or stripped per output format, tested; empty title impossible (row
  validation).

### 6.6 Links, connections, reference checks (F6, F11, F12)

- **User sees:** note/source detail shows Links out / Linked from (title-resolved
  where the target resolver knows the type, else `type id-prefix` as Inspector
  does today) and an Add-link form (target type select: project/task/milestone/
  note/source/decision; target select from live project rows; relation text).
  Research → Checks tab: grouped findings with jump buttons — Broken links
  (existing graph check, scoped to links touching this project's notes/sources
  where possible, else workspace list labelled as such), Notes with missing
  files, Duplicate note paths, Sources missing details (no authors, no year,
  no URL/DOI), Unlinked decisions (decision rows with no artifact_link in
  either direction), Orphan notes (no links and no tags).
- **Behavior:** one read-only service command computes all groups in Rust from
  repositories (no new tables); every row carries the ids needed to open the
  artifact. Add-link uses existing `create_link` after adding `research_source`
  to the graph target whitelist.
- **Stored:** existing `artifact_link` rows. **Edges:** target deleted between
  list and click → tab opens the existing "no longer exists" surface; relation
  empty → Validation from `ArtifactLink::new`.

### 6.7 Templates (F13)

- **User sees:** template select on the create-note form (None/Research/
  Reading/Idea/Meeting) with a one-line description; chosen starter becomes the
  new file's initial content.
- **Behavior:** built-in Rust catalogue (id, label, description, starter text)
  mirroring the Create `TEMPLATES` precedent, exposed via `list_note_templates`;
  TS mirrors ids/labels only. Starters are plain Markdown headings/scaffolding.
- **Stored:** starter bytes in the new note file. **Edges:** unknown template id
  → Validation listing valid ids; template never applied to existing notes.

### 6.8 Search (F14)

- **User sees:** Research search box (≥2 chars): results grouped Notes/Sources,
  each hit: title, snippet with `[match]` markers, and for notes `line N`
  (first matching line). Click opens the note/source tab; for notes the editor
  shows a "Found at line N" notice (pending-location plumbing only if the
  Create E9 mechanism has landed — §8 R5 note).
- **Behavior:** Rust service: for the active project, read each live note file
  (skip missing/binary/>2 MiB, count skips and report "N files skipped"), do a
  case-insensitive literal multi-token AND search in a pure module, cap hits
  (100) and snippet length; sources matched on title/authors/URL/DOI/publisher.
  Query tokens are literal text (no regex/FTS syntax reaches a parser).
- **Stored:** nothing (no index in v1). **Edges:** empty/short query → no hits
  with hint text; file changes between search and open → editor loads current
  content, line notice may be stale (labelled "last search").

### 6.9 Global integration

- Sidebar search: `search_index` rebuild gains `research_source` metadata rows
  (title + authors/url body) so sources appear in existing global search
  (`search.rs` one-block addition, shared file — §7).
- Command palette: sources listed like notes (`Open source …`) for the active
  project (shared-file edit, §7).
- Inspector: source title resolution + `research_source` tab sanitize/new-window
  branches, so source tabs behave like note tabs (shared-file edits, §7).

---

## 7. Architecture

Layering (unchanged rules): commands (thin) → services → repositories → DB;
`files.rs` remains the only project-file OS door; no studio→studio imports;
`core-api/client.ts` the only `invoke`; plain CSS tokens only.

### Frontend (all new except where marked shared)

| File | Contents |
|---|---|
| `src/studios/research/index.tsx` (replace) | Tab shell: Notes / Sources / Checks / Search views, `activeProjectId` gate like Plan. |
| `src/studios/research/NotesView.tsx` | Note table + create form + row actions (open/rename/delete/external). |
| `src/studios/research/NoteEditor.tsx` | Markdown source editor for note tabs; dirty guard registration; problem states. Exported for the shell note surface (shell→studio precedent: `ContainerEditor`). |
| `src/studios/research/SourcesView.tsx` | Source table + create form + detail (fields, tags, citation box, reading-note button). |
| `src/studios/research/ChecksView.tsx` | Reference-checks groups with jump buttons. |
| `src/studios/research/research-format.ts` (+ `.test.ts`) | Pure: slug/path derivation, title/tag validation mirroring Rust limits, status labels, byte/date formatting, citation + BibTeX builders, search-hit line formatting. |
| `src/core-api/types.ts` *(shared, append-only)* | `NoteInfo`, `NoteContent`, `ResearchSource`, `Tag`, `ResearchChecks`, `ResearchSearchHit` wire types. |

### Backend

| File | Contents |
|---|---|
| `src-tauri/src/core/research.rs` *(new, pure)* | Title/tag/year/status validation, slug + default paths, starter templates catalogue, literal-search matcher (tokens → matches with line numbers), checks classification helpers. No I/O. |
| `src-tauri/src/core/research_studio.rs` *(new service)* | NoteInfo listing, create/rename/delete note (file+row coordination), read/save note content (mtime+size, missing=Conflict, explicit create-file), external open, tag set/list, source CRUD + reading-note creation, checks aggregation, research search. Owns all disk coordination via `files.rs`. |
| `src-tauri/src/core/repositories.rs` *(shared)* | Note: `touch_note`, `update_note_title`, `soft_delete_note`, path lookup. Tags: create/get-by-lower-name/list-for-entities/set. Sources: CRUD + soft-delete. |
| `src-tauri/src/core/graph.rs` *(shared, 1 line)* | `research_source` in `target_exists` whitelist. |
| `src-tauri/src/core/workspace.rs` *(shared)* | `research_source` in `tab_target_active`. |
| `src-tauri/src/core/search.rs` *(shared)* | Source metadata rows in `rebuild_index`. |
| `src-tauri/src/commands/mod.rs` *(shared, append section)* | Thin adapters: `list_note_infos`, `create_research_note`, `read_note_content`, `save_note_content`, `create_note_file`, `update_note_title`, `rename_note_file`, `delete_note`, `open_note_external`, `list_note_templates`, `list_tags`, `set_entity_tags`, `create_research_source`, `list_research_sources`, `get_research_source`, `update_research_source`, `delete_research_source`, `get_research_checks`, `search_research`. Mutations emit `workspace-changed`. |
| `src-tauri/src/lib.rs` *(shared)* | Register new commands in `generate_handler!`. |
| `src-tauri/migrations/00XX_research_sources.sql` *(new)* | §5 table. Number = next free at build time (Create plan reserves 0009–0012; check dir + `persistence.rs` first). |
| `src-tauri/src/core/persistence.rs` *(shared, 2 lines)* | Append migration to `MIGRATIONS`, bump `LATEST_SCHEMA_VERSION`. |
| `src/shell/ArtifactSurface.tsx` *(shared)* | Note branch → `NoteEditor`; add `research_source` branch → source detail surface (reuse Research's component). Re-read immediately before editing (parallel session). |
| `src/shell/Inspector.tsx`, `src/shell/CommandPalette.tsx` *(shared)* | Source title + palette entries. |
| `src/design/shell.css` *(shared, append)* | Research section, token-only styles at file end. |

Note: `open_artifact_in_new_window` hardcodes `active_studio: "plan"`
(`commands/mod.rs:866`) — new-window opens of notes/sources land on Plan with
the tab winning. Fixing studio-by-type is a shared-file nicety; included in R4
only with a tiny match arm, flagged in the slice report.

### Storage paths

- Notes: `<project>/notes/<slug>.md` (new); legacy paths untouched wherever they are.
- Reading notes: `<project>/notes/<source-slug>-reading.md`.
- DB: `ngworkbench-cache.db` in Tauri app-data dir (existing); saves/search read
  files only via `files.rs` under the project's one root (D-011).
- Drafts/backups (R6, if approved as §11 Q8): mirror the Create editors plan
  paths (`editor/drafts/<id>/<window>.json`, `editor/backups/<id>/…` under app
  data) keyed by note id — final layout confirmed against whatever E3/E4 land.

### Safety, compatibility, recovery

- All mutations run under the existing `DbState` mutex; file+row writes are
  ordered (file-first for create with cleanup; write-then-touch-in-tx for save,
  Create precedent) so a failure leaves no half-state. Residual external-process
  race between final stat and rename is accepted and documented (§10).
- Missing note file on save = Conflict (never silent recreate); explicit
  create-file is a separate user action. Drafts (R6) never touch project files
  and are keyed per (note, window); recovery is explicit (Recover/Discard),
  never auto-applied over a changed disk file.
- Backward compatibility: old DBs migrate forward with safety copy; old notes
  (missing files, odd paths, duplicate paths/titles) are listed, flagged by
  checks, and never rewritten by migration or listing. No file format changes,
  so older builds open every research-created file fine.

---

## 8. Build slices (Phase 2, after approval)

Each slice: pure tests first where logic is pure; smallest covering check
(`npx vitest run <file>` / `cargo test --test <name>`), then full
`cargo test`, `cargo check --all-targets`, `npx vitest run`, `npm run build`;
update this plan if reality changed; log in `docs/research-studio-progress.md`;
`tauri:dev` acceptance as listed (owner-run visual check — this session does not
view UI or start/stop servers it did not start).

**R0 — Coordination check (no code).** Re-read `persistence.rs` + migrations dir
+ Create plan status; fix the research migration number; list shared files to
touch. Acceptance: recorded in progress log before R1.

**R1 — Note library backend + list UI.** Depends: R0.
Build: pure `research.rs` (slug/paths/validation/templates catalogue);
repositories (touch/title/soft-delete live in R1 only as needed by list);
`list_note_infos`, `create_research_note` (file+row), `update_note_title`,
`delete_note`, `open_note_external`, `list_note_templates`; types; NotesView.
Tests: Rust DB+disk (create writes file, collision suffix, DB-fail cleanup,
missing-file listing, rename title/file, delete to Trash, path traversal
rejected); Vitest `research-format` (slug/validation/labels).
Acceptance: create/rename/delete notes from Research in `tauri:dev`; files
visible in Finder; legacy missing-file notes show `Missing`.

**R2 — Note editor tab.** Depends: R1.
Build: `read_note_content`, `save_note_content` (mtime+size; missing=Conflict),
`create_note_file`; `NoteEditor` + guard registration; ArtifactSurface note
branch dispatch (shared edit).
Tests: Rust (round-trip, external change conflict with nothing written, missing
conflict, same-size edit detected by mtime+size where mtime differs, oversize/
non-UTF-8 refusal, create-file refuses existing); Vitest editor-status helpers
(line/col, words, saved label).
Acceptance: edit/save in tab; external edit → conflict message + Reload path;
dirty close asks; missing note offers Create file.

**R3 — Tags.** Depends: R1.
Build: tag repositories + `list_tags`/`set_entity_tags`; chips UI on notes;
tag filter on NotesView.
Tests: Rust (case-insensitive dedupe, remove keeps tag row, deleted entity
NotFound, name validation); Vitest tag normalization.
Acceptance: tag a note, filter by it, restart app, tags persist; files unchanged
(byte-compare a note file before/after tagging).

**R4 — Sources + reading notes + citations.** Depends: R1–R2.
Build: migration + `research_source` repositories/service/commands; SourcesView
+t detail; graph/workspace/Inspector/palette source integration (shared edits);
pure citation/BibTeX builders.
Tests: Rust (CRUD, reading-note auto-create + link, rollback on file failure,
delete keeps note, validation); persistence migration-from-current test;
Vitest citations (missing fields, escaping, key slugs).
Acceptance: add a source with URL/DOI; reading note opens with starter sections;
citation + BibTeX copy correctly; source opens from palette/search.

**R5 — Links UI, connections, checks, search.** Depends: R3, R4.
Build: link forms on note/source detail (existing `create_link`); ChecksView +
`get_research_checks`; `search_research` + SearchView; sidebar-search source
rows (`search.rs` shared edit). Location jump: use Create E9 pending-location
if landed, else line-number notice (§6.8).
Tests: Rust (checks groups incl. broken/missing/duplicate/unlinked/orphan;
search skips oversize/binary with counts, literal tokens, caps); Vitest hit
formatting.
Acceptance: each check group appears for a seeded bad case and its jump button
opens the right tab; search finds body text at the stated line.

**R6 — Drafts, backups, recovery (conditional on §11 Q8).** Depends: R2, Create
E3/E4 design landed or aligned.
Build: per-(note,window) drafts under app data, backup-before-overwrite,
recovery banner (Recover/Discard), caps/pruning mirroring editors plan §6.4.
Tests: Rust draft isolation/stale-base/backup-failure-abort; Vitest pure
scheduling/choice helpers.
Acceptance: type, force-quit, reopen → recovery banner; overwrite creates a
backup; changed-on-disk draft never auto-applies.

**R7 — Hardening.** Depends: R1–R5 (+R6 if approved).
Build: large-library behaviour (list/search caps already in; no DOM virtualization
unless measured need), keyboard/a11y sweep (labels, focus order, live regions
for status), empty states for every view, final docs touch in this plan.
Tests: full suites + build; pure benches only if a target in §9 is missed.
Acceptance: 200-note project fixture opens/searches without freeze; full
keyboard pass in `tauri:dev` listed as owner check.

---

## 9. Quality targets

- **No silent content loss:** create-new writes, conflict-on-change, explicit
  create-file, Trash-only deletion, failed saves keep editor text + draft.
- **mtime checks kept and strengthened:** save checks mtime **and** size;
  missing = Conflict. Drafts/backups never overwrite a changed file (backup is
  taken from current disk bytes before any overwrite; drafts are separate files).
- **Typed errors, no panics:** all failures `AppError` kinds; new Rust code
  avoids `unwrap`/`expect` on user data; messages name the field/path and, for
  content problems, the byte size or line where applicable (search hits carry
  line numbers; editor find is out of v1 scope).
- **Keyboard/accessibility:** real buttons/inputs with labels, `:focus-visible`
  token rings, `role="status"`/`role="alert"` regions, dirty state as text.
- **Large files do not freeze UI:** 2 MiB read/save/search caps (existing
  `MAX_TEXT_FILE_BYTES`), skipped-file counts in search, list views render
  rows only (no file bodies), Rust-side search (no whole-library text in the
  frontend).
- **Compatibility:** §7 — additive migration with safety copy; zero file-format
  changes; legacy notes survive untouched.

---

## 10. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Parallel Create session edits shared files (`commands/mod.rs`, `lib.rs`, `types.ts`, `shell.css`, `ArtifactSurface.tsx`, `persistence.rs`) | Merge conflicts, migration-number collision (their plan reserves 0009–0012) | R0 coordination check; append-only shared edits; re-read each shared file immediately before editing; research slice docs in this repo only. |
| `write_text_file` silent-recreate semantics | Research save could resurrect deleted files if reused naively | Research service pre-stats and treats missing as Conflict; explicit create-file command. (Fixing `files.rs` itself is the Create session's E4 — do not edit it here.) |
| Legacy notes point at missing/duplicate/shared files | Editor confusion, one note saving over another's file | File-status column, duplicate-path check finding, both rows surface conflicts via mtime+size; nothing auto-repaired. |
| External editor race (stat→rename window, same mtime+size) | Rare missed external change | Pre-rename re-stat inside `files.rs`; backup-before-overwrite (R6); residual risk documented, same as editors plan. |
| Two windows, same note | Draft/save confusion | Per-window drafts (R6); second save conflicts; guard is per-tab. |
| Search cost on huge libraries | Slow Research search | Rust-side, capped reads/hits, skip counts; FTS body index is the documented follow-up (§11 Q4). |
| Scope creep into browser/AI/graph-viz | Unapproved engine/network/AI decisions | Explicit drops in §4; each needs its own owner-approved roadmap. |

---

## 11. Open questions for the owner (recommendation each)

| # | Question | Recommendation |
|---|---|---|
| Q1 | Source excerpts: auto-created linked reading-note Markdown file (recommended), or `excerpt`/`reading_notes` text columns in the DB? | **Reading-note file.** Keeps D-011 (DB never sole copy of authored content), files work outside the app, zero format invention. DB columns would be simpler but lock text into the cache DB. |
| Q2 | Citation output: which styles? | **Plain author-year citation + BibTeX copy in R4.** More styles (APA/MLA/Chicago variants) are pure-function additions later; tell us if a specific style is required for v1. |
| Q3 | Web capture: manual URL only, or any in-app fetching in Research? | **Manual URL only.** Fetching/clipping needs the O-05 browser-engine decision; a half-built fetcher would be a stub. |
| Q4 | Search implementation: Rust literal body search in v1, or FTS5 body index? | **Literal search v1** (simpler, no index invalidation); move to FTS5 body index only if a real library makes it slow. |
| Q5 | Note delete/restore: Trash + soft-delete in v1, restore when? | **Trash + soft-delete in R1; restore as a small follow-up slice** aligned with the Create app-managed Trash (E7) if it lands first — avoids recording `~/.Trash` paths that can't be reliably restored. |
| Q6 | Note editor preview: plain Markdown source only in v1? (Research may not import Create's `DocumentEditor`/`markdown-model` — no studio→studio imports.) | **Plain source editor v1.** A research-local preview is a pure-TS addition later; extracting a shared editor module would mean editing Create-owned files — only with your explicit go-ahead. |
| Q7 | Template set: Research / Reading / Idea / Meeting — include Meeting? Bugs/retrospectives? | **Research, Reading, Idea, Meeting.** Meeting *planning* stays Operate; the starter is just Markdown. Bugs (Build) and retrospectives (Deliver) excluded. |
| Q8 | Drafts/backups/history for notes: build now, or align after Create E3–E5 lands? | **Basic conflict-safe save in R2; drafts/backups in R6 aligned to the editors storage design.** One draft/backup design for both studios beats two. |
| Q9 | Knowledge graph: connections list v1, visual graph later? | **List v1.** Visual layout needs its own design/performance pass; the list is keyboard- and screen-reader-friendly today. |
| Q10 | Decision log: keep CRUD only in Plan, Research links/read-only? | **Yes.** Duplicating it in Research would create two edit surfaces for one record. |

---

*End of plan. Phase 2 implementation notes: migration took the next free
number on disk (`0009_research_sources.sql`); R6 drafts/backups are implemented
note-scoped in `research_studio.rs` at the editors-plan §6.4 paths
(`editor/drafts/<note-id>/<window>.json`, `editor/backups/<note-id>/…`) because
Create E3/E4 had not landed when Research R6 was built — generalise into one
store when E3/E4 land. A read-only `get_decision` command + decision tab
surface were added (small shared edits) so Checks→decision jumps resolve.*
