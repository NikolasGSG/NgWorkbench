# NgWorkbench — Research Studio Upgrade Plan (Tiers A–C)

Status: **IMPLEMENTED 2026-12-31** (owner approved Tiers A–C and instructed
plan-then-build; slices U1–U6 built, U7 verification recorded in the work log).
Work log: `docs/research-studio-progress.md`. Base plan:
`docs/research-studio-plan.md`. Final suite numbers are in the work log's U7
entry — the tree is shared with parallel Build/Create sessions whose in-flight
tests can fail independently of Research code.

## 1. Scope and rules (unchanged)

- Research-owned files only, plus small append-only edits to shared files
  (re-read each shared file immediately before editing; parallel Build/Create
  sessions are active in this tree).
- No new dependencies. No studio→studio imports (in particular, no importing
  Create's `markdown-model`/`DocumentEditor`; the Research preview is a
  research-local pure module). Plain CSS tokens only. No stubs/TODOs.
- **No file-format change:** notes stay plain Markdown; BibTeX is an
  import/export interchange format for source metadata (new rows + reading
  notes), never written into note files except the generated citation line
  that already exists. Synthesis output is a new ordinary Markdown note.
- One additive DB migration for all upgrade tables (§4), numbered next-free
  on disk at build time (0010 was taken by the Build session; Research uses
  0011 — re-check before creating it).

## 2. Tier A — daily-use completeness

| # | Upgrade | Spec summary |
|---|---|---|
| A1 | Note editor: find/replace, outline, preview | Source/Split/Preview modes. Pure research-local Markdown block/inline model (`note-markdown.ts`) rendering safe React (no raw HTML; external links are text labels; `ngw://` links open artifacts). Preview task checkboxes toggle the source line. Outline lists headings with line numbers; click jumps caret+scroll. Find bar: literal, case toggle, count, next/prev, replace one/all, `Cmd/Ctrl+F` inside the editor. |
| A2 | Jump-to-line from Search | Search hit stores a pending line for the note; `NoteEditor` consumes it on load: caret at line start, scrolled into view, notice shown. Research-local pending-location module (no shared TabRef change). |
| A3 | Version history | Snapshot per successful save under `editor/history/<note-id>/` (cap 50, prune oldest). Commands: list/read/restore (restore goes through the conflict-safe save). History panel in the editor with a bounded line diff ("too large" fallback). |
| A4 | Research home + pins/recents | New default Home tab: pinned items, recent items, continue-reading sources, attention counts (delegate to Checks). Pins/recents recorded on note/source open (upsert, cap: 50 recent shown 10). |
| A5 | Checks quick-fixes | Missing file → Create file inline; unlinked decision → link-to-note inline; orphan → add-tag inline; broken link → remove link (new `delete_link`). Duplicate/thin groups keep open-jumps plus guidance text. |
| A6 | Tags in `NoteInfo` | Backend includes tags per note (one IPC round-trip instead of per-note fetches). |

## 3. Tier B — source-library depth

| # | Upgrade | Spec summary |
|---|---|---|
| B1 | BibTeX import/export + dedupe/merge | Export `research.bib` (collision-free, user-chosen folder) built in Rust. Import from pasted text or a `.bib` file path (≤2 MiB UTF-8); pure parser (brace/quote values, line-numbered errors); dedupe by normalized DOI or title+year against existing and in-batch; skipped count reported. Sources view lists possible-duplicate pairs with Merge (fields of keep win; tags union; links re-pointed/de-duplicated; dropped source soft-deleted; its reading note survives as a standalone note). |
| B2 | Citation styles | Plain/APA/MLA/Chicago author-date styles in the pure TS builder (Rust reading-note citation line stays the plain style). Style picker in source detail; missing fields omitted; tested per style. |
| B3 | Reading pipeline | Sources view Table/Pipeline toggle; pipeline groups To read/Reading/Read with advance/retreat buttons (new status-only command). |
| B4 | Restore + bulk actions | Deleted notes/sources list with Restore (row un-delete; note file may need explicit Create-file afterwards — stated in UI). Checkbox multi-select in Notes (bulk tag-union, bulk delete) and Sources (bulk status, bulk delete), two-step confirms. |
| B5 | Saved views | `research_saved_view` rows (kind notes/sources; JSON filter: tag/text for notes, status/type/text for sources). Save/apply/delete in each view. |

## 4. Tier C — knowledge features

| # | Upgrade | Spec summary |
|---|---|---|
| C1 | Visual knowledge graph | `list_project_links` command; pure TS layout (deterministic rings by type + degree radius, fixed-iteration relaxation); SVG with type filter, zoom +/-/reset, click-to-open, and an accessible button list mirror. |
| C2 | Synthesis view | Anchor picker (note/source/task/decision); collects 1-hop linked notes (optional 2-hop), extracts headings + first paragraph per note via the A1 model; read-only assembled outline; "Save as note" creates a new Markdown note assembling headings, `ngw://` links, and snippets (new `create_research_note_from_content` command). |
| C3 | FTS5 body search + folder import | Search refreshes a per-note FTS meta cache by mtime/size on each query (external edits picked up; missing/oversize/non-UTF8 skipped+counted), then FTS5 returns hits; line numbers recomputed by the literal matcher on the hit file. Folder import adopts `.md` files from a user-chosen folder into `notes/` (collision-free, H1-or-filename titles, skip counts). |

### Migration 0011 (all upgrade tables, additive)

```sql
CREATE TABLE research_pin (entity_type TEXT NOT NULL, entity_id TEXT NOT NULL,
  pinned_at INTEGER NOT NULL, PRIMARY KEY(entity_type, entity_id));
CREATE TABLE research_recent (entity_type TEXT NOT NULL, entity_id TEXT NOT NULL,
  last_opened_at INTEGER NOT NULL, open_count INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY(entity_type, entity_id));
CREATE TABLE research_saved_view (id TEXT PRIMARY KEY, project_id TEXT NOT NULL
  REFERENCES project(id), kind TEXT NOT NULL CHECK(kind IN ('notes','sources')),
  name TEXT NOT NULL, filter_json TEXT NOT NULL, position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0);
CREATE TABLE research_search_meta (note_id TEXT PRIMARY KEY REFERENCES note(id),
  mtime INTEGER NOT NULL, size_bytes INTEGER NOT NULL, indexed_at INTEGER NOT NULL);
CREATE VIRTUAL TABLE research_search_fts USING fts5(note_id UNINDEXED, title, body);
```
Existing files/rows: untouched. Safety copy precedes migration as usual.

## 5. Build slices

- **U1 (A1,A2,A6):** `note-markdown.ts` pure model + tests; NoteEditor modes/find/outline/preview/task-toggle; pending-location; tags in `NoteInfo` (+Rust tests). Check: vitest new files + build.
- **U2 (A3,A4):** migration 0011 (pins/recents/saved-view/FTS tables); snapshots+history commands+panel+diff; pins/recents commands; Home view. Check: cargo research tests + vitest.
- **U3 (A5):** `delete_link`; Checks quick-fixes. Check: cargo + vitest.
- **U4 (B1–B5):** BibTeX pure Rust export/import + dedupe/merge service+commands+UI; citation styles; pipeline+status command; restore+bulk; saved views UI. Check: cargo + vitest.
- **U5 (C1,C2):** `list_project_links`; graph layout pure module + SVG view; synthesis view + create-from-content. Check: vitest layout/model + cargo.
- **U6 (C3):** FTS refresh+search; folder import. Check: cargo (external-edit refresh, import skips).
- **U7:** hardening — full suites, a11y/keyboard pass in code, plan/progress updates. `tauri:dev` visual acceptance remains an owner check (headless; never start/stop others' servers).

Quality bar per slice: smallest covering test first, then the full
`cargo test` / `npx vitest run` / `npm run build` / `cargo check --all-targets`
before claiming the slice; typed errors with line numbers for parsers
(BibTeX, Markdown refusal-free rendering); no panics on user data; large-file
caps (2 MiB) preserved everywhere, FTS refresh bounded by changed files.

## 6. Risks

- Parallel sessions editing shared files/migrations (mitigated: R0 rechecks,
  one 0011 migration, append-only edits, re-read before edit).
- Two Markdown renderers (Create's and Research's) drifting — accepted
  tradeoff of the no-studio-imports rule; Research renderer is deliberately
  smaller (source is authoritative; preview is a view).
- Snapshot/FTS growth — caps (50 versions/note) and meta-refreshed FTS bound it.
- BibTeX parser edge cases — conservative grammar, line-numbered errors,
  import never overwrites existing sources (dedupe = skip).
