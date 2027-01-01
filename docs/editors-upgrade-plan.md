# Stage B Create Editors — Enterprise Upgrade Plan

Status: **APPROVED 2026-12-30 — implementation started with slice E1. F1 and F2 approved; Q3–Q9 apply as recommended.**
Date: 2026-12-30

Owner decisions (2026-12-30): the plan is approved. **Q1 (F1 slide speaker notes) approved** and **Q2 (F2 canvas styles) approved**; Q3–Q9 apply as recommended. F1 and F2 are now accepted slices in the execution order. Any format change beyond F1/F2 still needs explicit owner approval.
Scope: the four built-in editors in the Create studio of NgWorkbench: Document (Markdown), Slides (Markdown outline), Spreadsheet (RFC 4180 CSV), and Canvas (`{nodes, edges}` JSON).

## Evidence read for this plan

- `progress.md` (all checkpoints through the editors audit remediation).
- Create studio: `index.tsx`, `ContainerEditor.tsx`, `DocumentEditor.tsx`, `MarkdownPreview.tsx`, `SlidesEditor.tsx`, `SpreadsheetEditor.tsx`, `CanvasEditor.tsx`, `EditorProblem.tsx`.
- Pure models and tests: `markdown-model.ts`, `slides-model.ts`, `csv-model.ts`, `formula-model.ts`, `canvas-model.ts`, `editor-history.ts`, `container-format.ts`, and their `*.test.ts` files.
- Backend: `core/create_studio.rs`, `core/containers.rs`, `core/files.rs`, `core/search.rs`, `core/backup.rs`, `core/repositories.rs`, `core/graph.rs`, `core/persistence.rs`, `core/domain.rs`, `error.rs`, `commands/mod.rs`, `lib.rs`.
- Schema: migrations `0001`–`0008`; tests `tests/create_studio.rs`, `tests/containers.rs`, `tests/persistence.rs` and the existing Rust/Vitest setup.
- Shell and storage: `shell/App.tsx`, `Sidebar.tsx`, `CommandPalette.tsx`, `ArtifactSurface.tsx`, `Inspector.tsx`, `Tabs.tsx`, `workspace/state.ts`, `workspace/context.tsx`, `core-api/*`, `design/tokens.css`, `design/shell.css`, `package.json`, `Cargo.toml`, `vite.config.ts`, `docs/FULL-APP-PLAN.md`, `docs/ARCHITECTURE.md`, `docs/DECISIONS.md`.

Baseline recorded in `progress.md` (not re-run for this planning-only turn): Vitest 255 passed in 19 files; `npm run build` passed (96 modules); `cargo test` 241 passed, 0 failed, 1 ignored (live Keychain); `cargo check --all-targets` clean. The UI was never viewed (headless).

---

## 1. Goals and out of scope

### Goals

1. Bring all four editors to one professional workbench standard: safe saves, drafts and recovery, version history and backups, conflict resolution, undo/redo, find/replace, command palette, settings, status bar, references, exports, accessibility, and predictable performance.
2. Make the Create studio a real library: duplicate, rename, move, app Trash and restore, recent files, pinned favorites, quick open, full-container search with jump-to-location, and a per-container activity log.
3. Keep the documented file formats and the format gate: Markdown, the slide outline, RFC 4180 CSV, and canvas `{nodes, edges}` JSON stay the editable sources. Derived exports never rewrite the source file.
4. Preserve data: never overwrite a file that changed on disk, never silently lose user text, never truncate or normalize content secretly, and never erase files permanently from the app.
5. Meet the stated quality bars: typed errors, pure tested logic, keyboard access, labelled controls, visible focus, consistent layout and wording, clear limits, measured performance, and documentation updates in every slice.
6. Keep architecture rules: commands → services → repositories; no studio-to-studio imports; `client.ts` is the only `invoke` door; plain CSS tokens only; no stubs or TODOs; no new dependencies for the accepted scope.

### Out of scope

- Word/PowerPoint/Excel-class Office formats, rich slide layouts/themes stored on disk, multi-sheet spreadsheets, stored spreadsheet cell formatting, and any format-conversion or fidelity promise (Wave 6).
- Direct PDF or PNG file generation. System print-to-PDF and HTML/SVG/text exports are in scope only without new dependencies.
- Collaboration, accounts, cloud sync, permissions, and remote services. This stays a single-user, local, file-backed app.
- Inventing an identity for an external disk editor: the activity log cannot know the OS user or process; it records only "NgWorkbench" versus "Outside the app" and the time the app detected the change.
- A background file watcher. Change detection stays on-demand plus draft/save/open checks.
- Replacing the editors with third-party libraries; no new runtime or development dependencies.
- Custom folder trees or drag-move between folders. "Move" means move a container to another project (kind folder, collision-free name).
- Speaker notes and canvas shapes/colors/styles unless the owner approves the two format extensions in §4 (conditional slices F1 and F2).
- Permanent purge/empty-Trash actions in the app; the user can remove files with Finder.
- Commits, pushes, machine/network/credential actions, or changes to Studio A (Plan) behavior outside shell integration needed for containers.

---

## 2. Current gaps against the feature list and quality bars

| Area | Current state | Gap / impact |
|---|---|---|
| Shared workbench | `ContainerEditor` shows title, Save/Discard/Reload/Back, dirty text, shortcuts, Focus overlay. Editors live inline under Create, not in workspace tabs. | No container tabs, close-tab guard, shared status bar, read-only mode, consistent empty/error regions, or standard toolbar across kinds. `beforeunload` may not cover Tauri window close. |
| Undo/redo | Spreadsheet and canvas have bounded history with coalescing. Document uses native textarea undo; Slides has none. | Toolbar/programmatic edits in Document and all Slides edits do not share a reliable undo stack; shortcut coverage is inconsistent. |
| Find/replace | Document has literal find/replace with case option. | Missing in Slides, Spreadsheet, and Canvas; no shared matcher/location model. |
| Palette/shortcuts | Shell palette opens studios, projects, tasks, notes, tabs. `Shortcuts` panel lists some keys. | Palette has no editor actions; shortcut list is incomplete (no print/export/settings/help/read-only; no full editor command list). |
| Settings | `settings` table exists; `core/settings.rs` is an empty module. | No settings commands or UI; no word wrap, font size, tab size, autosave interval, slide theme memory, number display, or slide word limit. |
| Drafts/autosave | Only in-memory dirty state and `beforeunload`. | Crash/reload loses everything since last Save; no recovery marker, no per-window drafts, no window-close guard tied to drafts. |
| Save safety | `write_text_file` checks mtime; missing file is silently recreated; failed save returns an error string. | Same-mtime/size changes and missing files are not distinguished; no structured conflict payload or side-by-side conflict view; no backup before overwrite. |
| History/activity | None. | No snapshot per save, list, diff, restore, caps, backup copy, or activity timeline. |
| Library | Create lists containers; delete moves the file to `~/.Trash` and soft-deletes the row without recording the trash path. | No restore, duplicate, rename, move, recent, pins, quick open, or Trash view. Deleted files cannot be reliably restored by the app. |
| Search | FTS5 indexes projects/tasks/notes/file refs only; Sidebar opens entity tabs. | Container content is not indexed; hits cannot open the right editor at a line, cell, node, or edge. |
| References | Create has manual artifact links; Inspector shows links/backlinks. | No insert-reference picker in editors, no jump from document text, no content-synced links, no milestone surface. |
| Export/print | Byte-for-byte `export_container` copy only. | No HTML document, HTML slide deck, HTML spreadsheet, SVG canvas, print styles, or print action. |
| Drag/drop/paste | Canvas drags nodes/links; spreadsheet handles TSV paste with a 50,000-cell cap. | No slide drag reorder, no box selection/multi-drag, no text/file drops, no shared large-paste/CRLF guard, no trailing-space policy. |
| Document | Split/Source/Preview, outline jump, formatting toolbar, find/replace, stats, spellCheck. | Task boxes are display-only; no table row/column helper; outline cannot rename; no shared undo/redo; no HTML export/print; no table/task editing UI. |
| Slides | Stage, filmstrip thumbnails, themes/layouts (view-only), duplicate, up/down move, presenter with timer/counter/next. | Reorder is button-only; no grid overview, per-slide word count/limit, find/replace, undo/redo, drag reorder, notes (format-blocked), or HTML export. |
| Spreadsheet | Formulas (SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, IF, ROUND, ABS, LEN, UPPER, LOWER, CONCAT, AND, OR, NOT), range/TSV, undo/redo, stats for selection, rows/cols add/remove. | No sort/filter, dedupe, fill down, absolute refs (`$A$1`), formula ref rewrite, aimed insert/delete, froze header, totals row, row/column stats, find/replace, or number display; insert/delete always below/right; references never adjust (documented limitation). |
| Canvas | Zoom/pan/fit, snap, minimap, single-node drag/duplicate/delete/nudge, drag-to-connect, link form/list, undo/redo. | No box multi-select, keyboard move for groups, alignment guides, align/distribute/auto-layout, node search, object lock, focusable nodes, style/shape/color (format-blocked), or SVG export. |
| Large files | 2 MiB read/save cap; whole document/CSV/canvas renders in DOM; whole-grid formula evaluation on every change. | No deferred parsing, windowed rendering, bounded diff, or performance targets; large files can freeze the UI. Canvas JSON errors lack line numbers. |
| Accessibility | Basic labels and some ARIA roles exist. | Canvas nodes are pointer-only; grid cells/headers lack complete labels/selection rules; focus behavior across toolbar/modal/conflict views is not audited; status messages are inconsistent. |
| Tests | 255 Vitest tests (pure logic), 241 Rust tests (DB/disk/pure), no DOM tests. | New backend behavior and pure models need tests per slice; performance needs a measurement harness; UI checks remain `tauri:dev` owner checks. |

---

## 3. Feature decisions

Decision values: **Keep** = build as listed; **Change** = build with the stated scope change; **Drop** = not in this upgrade; **Ask owner** = format-gated, do not build until answered.

### Cross-cutting (all four editors)

| ID | Feature | Decision | Reason |
|---|---|---|---|
| C1 | Undo and redo with usual shortcuts | Change | Spreadsheet/canvas exist. Add snapshot-based undo/redo for Document (text + selection) and Slides (structured deck), and shared `Cmd/Ctrl+Z`, `Shift+Z`, `Ctrl+Y` handling that does not fight native text fields. |
| C2 | Find and replace inside the open file | Change | Document exists. Add shared literal matcher (case option) to Slides, Spreadsheet, and Canvas (node titles, edge labels, deck title, bullets, raw cells). |
| C3 | Command palette for common actions | Change | Extend the existing shell palette with commands registered by the active editor (Save, Find, Focus, Read-only, formatting, export, history, etc.). No new studio imports. |
| C4 | Keyboard shortcut list in the app | Change | Keep the panel; make it complete per editor, openable from the palette and a `?` button, with shared and editor keys. |
| C5 | Per-editor settings: word wrap, font size, tab size, autosave interval, theme where it fits | Keep | Store per-kind defaults in the existing encrypted `settings` table under `editor.settings.<kind>`. Themes fit Slides (existing view-only themes); no invented theme system for the other kinds. Settings never go into project files. |
| C6 | Autosave draft, crash/reload recovery, clear unsaved marker | Keep | One draft per (container, window), debounced after edits and at least every interval, atomic file write under app data. Recovery banner on open; dirty dot + status text; Tauri close guard plus `beforeunload`. |
| C7 | Local version history: snapshot per save, list, diff, restore, cap | Keep | Snapshots on every successful save under app data; list, read, bounded diff, restore through the safe-save path. Caps and pruning follow §6.4; newest never pruned, oldest pruned first. |
| C8 | Backup of the file before overwrite | Keep | Before replacing an existing regular file, copy its exact bytes to a backup file under app data. Caps: 10 backups / 20 MiB per container. If backup fails, Save aborts and nothing is written. |
| C9 | Read-only preview mode; split view where it fits | Keep | Shared Read-only toggle disables edits/drafts/Save. Document keeps Split/Source/Preview; Slides uses stage+grid, Spreadsheet uses formula bar+grid, Canvas uses canvas+inspector. |
| C10 | Status bar: position, line/cell, word count, byte size, last saved | Change | Unify existing scattered counters into one shared status bar fed by each editor; shows line:col, cell/range, slide, selection counts, words/reading time, bytes, saved/draft times, unsaved marker. |
| C11 | Insert links to project items and jump back | Keep | Use standard Markdown link syntax with an internal `ngw://<type>/<id>` URL in all four text formats (no format change). Picker inserts label + URI; click jumps; missing targets stay as text. Content links are synced to `artifact_link` with `origin='content'`. |
| C12 | Duplicate, rename, move container from Create | Keep | Duplicate copies bytes to a new container and collision-free path; rename updates title and optionally the file name (same folder, suffix on collision); move copies with verification into another project and trashes the source after success. |
| C13 | Trash and restore for containers | Change | Replace "move to system Trash and forget the path" with an app-managed Trash under app data (`trash/<container-id>/` + metadata JSON), so Restore works reliably. Legacy pre-upgrade deletions have no recorded path and cannot be restored; they are shown as unavailable. |
| C14 | Search across all containers from Create, open at the right place | Keep | Add a Rust search service with an encrypted FTS5 index kept fresh by mtime/size, scoped to the active project (all projects when none is active). Hits carry container id, match index, and snippet; a pure TS locator resolves line/cell/node/edge and opens the container tab there. |
| C15 | Recent files, quick open, pinned favorites | Keep | Record opens in `container_recent`; pins in `container_pin`; show pins/recent in Create; include live containers (pinned first, then recent) in quick open/palette. Trashed containers are excluded. |
| C16 | Activity log per container: who changed the file and when | Change | Log in-app saves, restores, draft recovery/discard, duplicates, renames, moves, trash/restore, exports, and detected external changes. Actor is `NgWorkbench` or `Outside the app`; time for external changes is detection time (no watcher). No invented OS identity. |
| C17 | Print and export where the format allows | Change | Add self-contained HTML exports (Document, Slides deck, Spreadsheet), standalone SVG (Canvas), existing byte-for-byte text copy, and Print via the WebView/system print dialog where available (Save as PDF through that dialog). Do not generate PDF/PNG files directly. |
| C18 | Drag and drop of text and files where it fits | Change | Text drops insert at cursor/cell/selection; slides support drag reorder; OS file drops onto Create show a validate-then-confirm preview and create a container from dropped text. No drag-out. Native file-drop availability is an owner check on macOS. |
| C19 | Paste handling: large pastes, CRLF, trailing whitespace | Keep | Normalize CRLF/CR to LF in text models on paste; preserve trailing spaces (Markdown hard breaks); offer opt-in "Trim trailing spaces on save" (default off); guard large pastes with a clear refusal instead of truncation; spreadsheet accepts CRLF TSV/CSV. |

### Document

| ID | Feature | Decision | Reason |
|---|---|---|---|
| D1 | Markdown toolbar: bold, italic, heading, list, quote, code, link, table | Keep | Toolbar already covers these; complete labels, focus behavior, and table action integration. |
| D2 | Table helper: add/remove rows and columns, edit cells | Keep | Add a pure table model (parse/serialize pipe tables, preserve alignment, escape `|`) and a table editing panel; source remains Markdown. |
| D3 | Task-list checkboxes | Keep | Preview checkboxes become interactive buttons that rewrite `- [ ]`/`- [x]` on the matching source line; source users can still type markers. |
| D4 | Outline panel with jump and rename | Keep | Jump exists; add inline rename that changes only the heading text on that source line, preserving level and surrounding content. |
| D5 | Find, word count, reading time | Keep | Already implemented; reuse the shared find helper and status bar; reading time stays 200 words/minute, rounded up. |
| D6 | Focus mode hides interface around text | Change | Use one shell-level Focus mode that hides sidebar, tabs, inspector, and editor chrome; Document shows its source (or active split pane) full width. Esc exits unless a child cancelled something. |
| D7 | Spell check from the browser | Keep | Keep native `spellCheck` on textareas/inputs that accept prose (source, bullets, table cells, node titles, notes). No custom dictionary. Verify WebView behavior in `tauri:dev`. |
| D8 | Export to HTML | Keep | Self-contained HTML from the safe preview model; no scripts, no remote assets, raw HTML stays escaped text; collision-free export file. |

### Slides

| ID | Feature | Decision | Reason |
|---|---|---|---|
| S1 | Slide navigator with thumbnails | Keep | Existing filmstrip; make thumbnails windowed for large decks and expose selection/position accessibly. |
| S2 | Duplicate and reorder by drag | Keep | Duplicate exists. Add pointer drag reorder with keyboard up/down move retained; no HTML5 drag dependency. |
| S3 | Present mode: one slide, next/previous keys, counter | Keep | Existing overlay with timer/progress/next preview; keep and include in shortcut sheet and read-only respect. |
| S4 | Notes for each slide | Ask owner | Outline has no notes field. Needs format extension F1; see §4 and F1 slice. |
| S5 | Grid view of all slides | Keep | New all-slides overview with thumbnails, numbers, word counts/limit badges; click selects and returns to stage view. |
| S6 | Per-slide word count and limit warning | Keep | View-only count of visible title/bullet words; default **40 words per slide**, configurable 10–200 in Slides settings; warning never blocks save and is not stored in the file. |
| S7 | Export to an HTML slide deck | Keep | Self-contained HTML with inline CSS and minimal inline JS for arrows/Space/Home/End/Esc, visible slide counter, and print CSS that prints all slides. |

### Spreadsheet

| ID | Feature | Decision | Reason |
|---|---|---|---|
| P1 | Formulas: SUM, AVERAGE, MIN, MAX, COUNT | Keep | Already supported (plus more functions). Add absolute/relative reference support so fill/sort/insert semantics are sound; formulas stay raw `=...` text in CSV. |
| P2 | Sort and filter on a column | Keep | Filter is view-only (clears on reload; excluded rows not deleted). Sort reorders CSV rows (undoable, confirm count) and rewrites relative formula references to keep pointing at the same cells where possible; unsupported/cyclic results stay transparent. |
| P3 | Range selection, copy/paste cell blocks | Keep | Existing range selection, TSV copy/paste, and status summaries; keep selection semantics and extend tests. |
| P4 | Paste of tab-separated text from other apps | Keep | Existing TSV parser; add CRLF/lone-CR handling, quoted fields, 50,000-cell guard message with line number, and paste-into-range fill. |
| P5 | Fill down; insert/delete row or column at a chosen place | Change | Add Fill down (formula refs shift per row; `$` anchors stay fixed). Replace below/right-only inserts with explicit above/below/left/right choices and delete active row/column while rewrites all formulas for shifted refs; dead refs become `#REF!`. This supersedes the old "never rewrites" limitation. |
| P6 | Totals row and column stats in status bar | Keep | "Add totals row" appends SUM formulas for numeric columns; status bar always shows count/sum/average/min/max for the active range and active row/column. No stored metadata. |
| P7 | Frozen header row | Keep | View-only toggle in settings/toolbar; sticky first row while scrolling; never written to CSV. |
| P8 | Find/replace; remove duplicate rows | Keep | Find/replace raw cell text (reports cell refs; replace one/all; formula-safe). Remove duplicate rows compares full normalized row values, keeps first, reports/removes count with undo and confirm. |
| P9 | Number display settings where the format allows | Change | CSV stores raw text only, so number display is a view-only per-editor setting (General, fixed 0–4 decimals, thousands separators, percent). Displayed numbers/formula results change; raw cells, formula bar, and saved CSV do not. |

### Canvas

| ID | Feature | Decision | Reason |
|---|---|---|---|
| N1 | Zoom, pan, fit to screen | Keep | Existing; add keyboard zoom/fit shortcuts and status-bar zoom. |
| N2 | Snap to grid and alignment guides | Keep | Snap exists. Add temporary alignment guides when a dragged node lines up with another node's edges/centres; guides are view-only and never alter coordinates. |
| N3 | Multi-select with drag box; keyboard move | Keep | Add marquee selection on empty drag, Shift/Cmd-click toggle, group drag preview + one undo commit, keyboard nudge/delete/duplicate for all selected nodes, Esc clears selection. |
| N4 | Duplicate, align, distribute, auto-layout | Keep | Duplicate applies to selection; align left/centre/right/top/middle/bottom and distribute horizontally/vertically; auto-layout horizontal/vertical/grid; all move nodes only and create one undo step. |
| N5 | Edit a link by dragging from node to node | Keep | Existing handle drag-to-connect; extend to work from multi-selection focus and keep reverse links allowed. |
| N6 | Shape, color, and style for nodes and links if the format can hold them | Ask owner | Current strict schema cannot hold styles. Needs format extension F2; see §4 and F2 slice. |
| N7 | Minimap | Keep | Existing; minimap renders all nodes scaled and gets an accessible name; the main canvas culls off-viewport objects only when above 200 nodes (see N7 and §6.1). |
| N8 | Node search | Keep | In-canvas find bar finds/replaces node titles and edge labels, selects and centres each match, shows match count. |
| N9 | Object lock | Change | App-local lock state per container keyed by node/edge id in app data (not the canvas file). Locked objects cannot be moved, edited, deleted, or used as new link endpoints until unlocked; state survives reopening here but does not travel with the file. |
| N10 | Export to SVG | Keep | Standalone SVG generated from the canvas model (nodes, node titles, links, arrowheads, labels), using system colours/patterns; no scripts or remote assets; collision-free `.svg` export. |

### Summary by gate group

| Group | Items |
|---|---|
| No format change | All accepted Keep/Change rows above, including derived exports, app-local settings/locks, drafts/history/backups, library/search, and internal `ngw://` links. |
| Needs format change (owner) | **F1** slide speaker notes; **F2** canvas node/link styles. |
| Needs new dependency | None for the accepted scope. Direct PDF/PNG generation and editor libraries are excluded. |
| Outside the local app | None accepted. External-edit actor identity is limited to "Outside the app"; no OS user/process lookup, accounts, cloud, or collaboration. |

---

## 4. Format, dependency, and locality split

### No format change

All Keep/Change rows except F1 and F2. Specifically:

- Markdown documents stay Markdown. Tables, task checkboxes, renamed headings, `ngw://` links, focused/preview state, and HTML export are derived or content-level changes inside Markdown.
- Slide files stay `# Deck`, `## Slide`, `- bullet` outlines. Grid view, themes, limits, drag reorder, word counts, HTML export, and notes **only if F1 is approved** are additive behavior; themes/layouts remain view-only.
- Spreadsheet files stay RFC 4180 CSV. Formulas remain raw `=...` text; `$` anchors, rewritten references, fill, sort/filter, totals rows, freeze, number display, and HTML export do not add fields. View-only state never writes to CSV.
- Canvas files stay strict `{ "nodes": [...], "edges": [...] }` JSON with the current fields unless F2 is approved. Selection, guides, layout, lock (app-local), search, and SVG export do not add fields.
- Drafts, version snapshots, backups, Trash, recents, pins, activity, editor settings, and the search index live under app data or the encrypted cache DB. They never modify the documented project formats.
- Derived exports are outputs, not formats of the editable container. `export_container` byte copying stays unchanged.

### Needs a format change — approved by owner (2026-12-30)

#### F1 — Slide speaker notes (approved 2026-12-30)

- Format: the existing Markdown slide outline, extended with one optional fenced notes block per `##` slide. The block starts on a flush-left line `::: notes` and ends on a flush-left line `:::`; every line between is note text (blank lines allowed, indentation preserved; an indented `:::` is note text). It must appear inside a `##` slide section, after the slide header and its bullets (or directly after the header when the slide has no bullets), and before the next `##` slide or end of file. One block per slide; the `# Deck` title has no notes. Any other flush-left line starting with `:::` is refused with a line number, and a nested flush-left `::: notes` is refused. An exact `:::` line closes the block, so notes cannot contain a line equal to `:::` (documented limitation). Notes are ignored by stage layout and word-limit counts.
- Exact **before** file:

```markdown
# Roadmap

## Goals

- Ship v1
- Keep files local
```

- Exact **after** file (notes added to the first slide):

```markdown
# Roadmap

## Goals

- Ship v1
- Keep files local

::: notes
Mention the beta date. Keep this slide under two minutes.
:::
```

- Existing files: every valid outline without notes parses exactly as before and serializes without notes blocks. No migration, no file rename, no extension change.
- New files: the updated parser accepts notes; serializer writes the block only when a slide has non-empty notes. Empty note text removes the block (an explicit user edit, not a silent save drop).
- Old app builds: their parser refuses `::: notes` with a line number and never rewrites the file. This is safe refusal, not data loss, but files saved with notes cannot be edited in older builds.
- Owner decision (2026-12-30): **approved**. It keeps one file and one source of truth; speaker notes are core to present mode and HTML deck export.

#### F2 — Canvas node and link styles (approved 2026-12-30)

- Format: the existing `.canvas` JSON gains optional fields; unknown fields are still refused. Nodes may add `"shape"` (`rounded` | `pill` | `note` | `plain`, default `rounded`) and `"color"` (`default` | `accent` | `quiet` | `alert`, default `default`). Links may add `"style"` (`solid` | `dashed` | `dotted`, default `solid`) and `"color"` (same four values, default `default`). Width/height stay 160×46; geometry and edge anchors are unchanged.
- Exact **before** file:

```json
{
  "nodes": [
    { "id": "node-1", "title": "Research", "x": 32, "y": 32 },
    { "id": "node-2", "title": "Notes", "x": 296, "y": 32 }
  ],
  "edges": [
    { "id": "edge-1", "from": "node-1", "to": "node-2", "label": "feeds" }
  ]
}
```

- Exact **after** file (optional style fields added):

```json
{
  "nodes": [
    {
      "id": "node-1",
      "title": "Research",
      "x": 32,
      "y": 32,
      "shape": "pill",
      "color": "accent"
    },
    {
      "id": "node-2",
      "title": "Notes",
      "x": 296,
      "y": 32
    }
  ],
  "edges": [
    {
      "id": "edge-1",
      "from": "node-1",
      "to": "node-2",
      "label": "feeds",
      "style": "dashed",
      "color": "quiet"
    }
  ]
}
```
- Existing files: missing optional fields mean defaults. The serializer omits default-valued style fields, so old unstyled files still round-trip without gaining fields. Files with styles are v2 canvas files with the same extension and shape.
- Old app builds: their strict parser refuses unknown fields with a line/column and never rewrites the file.
- Owner decision (2026-12-30): **approved**. It is additive, keeps the geometric model, and lets shape/color/style be exported to SVG; N6 and F2 are in scope.

### Needs a new dependency

None for the accepted scope. No parser/formatter library, icon library, CRDT/sync library, PDF library, or rasterizer is added. Print uses the WebView/system print dialog; HTML/SVG exporters are pure string builders; timers, drag/drop, and Workers (only if a measured target fails) are platform APIs. Direct PDF/PNG files would need a new dependency or brittle rasterization and stay out of scope.

### Outside the local app

None accepted. The only feature that touches outside data — the activity log's "who" — is limited to what the app can know locally: in-app actions versus an external disk change detected at open/save/refresh. Identifying an OS user or process is outside this app; no accounts or collaboration are added.

---

## 5. Feature specifications

Notation: each spec lists what the user sees, how it behaves and stores data, and edge cases. IDs match §3.

### 5.1 Shared editor contract and cross-cutting features

**Shared frame (basis for all specs).** Every container opens as a workspace tab. The header shows title, kind, relative path, and a dirty dot. Row 1 has consistent controls in this order: Back, Undo/Redo (where supported), view controls, editor tools, Find, History, Activity, Export, Read-only, Focus, Settings, Shortcuts. Row 2 is Save, Discard changes, Reload from disk. Notices and errors always appear in the same region below the toolbar (`role="status"` for notices, `role="alert"` for errors). The status bar is at the bottom. Back or closing a dirty tab opens one shared confirm dialog with Save, Discard, and Cancel; a failed save keeps the dialog open with the error and the text intact. Empty states exist for zero slides, an empty sheet, an empty canvas, no matches, no history, no activity, no search results, missing file, and unreadable file.

- **C1 Undo/redo.** Document uses a bounded pure text-snapshot history (text + selection, coalesced typing bursts, toolbar edits as discrete steps). Slides uses the shared structured `History<SlideDeck>` helper. Spreadsheet and Canvas keep the existing helper and cover every new operation (fill, sort, format-view changes excluded, layout/align, lock excluded). Shortcuts: `Cmd/Ctrl+Z`, `Cmd/Ctrl+Shift+Z`, `Ctrl+Y`; ignored inside an active cell editor except its own draft undo. Data stored: in memory only; history is not persisted. Edge cases: undo after Save restores editor text as unsaved (not written to disk); redo clears on a new edit; limit 100 steps; reload resets history; no-op operations add no step.
- **C2 Find/replace.** One shared literal matcher (case-sensitive toggle, wraps, counts `n of m`, Enter/Shift+Enter navigation, Esc closes). Document searches source; Slides searches deck title, slide titles, bullets, and notes when F1 exists; Spreadsheet searches raw cell text and lists cell references (e.g. `B4`); Canvas searches node titles and edge labels. Replace one/all shows a count. Data stored: none (view state). Edge cases: query longer than limits refused with a message; replacements never match inside the query after replacement; invalid-format files show the refusal panel, not find; empty query disables actions.
- **C3 Command palette.** The shell palette keeps navigation items and adds "Editor" commands published by the active editor through a shell-neutral command registry in workspace context (id, label, hint, shortcut, enabled, run). Commands include Save, Discard, Reload, Find, Replace, History, Activity, Read-only, Focus, Settings, Shortcuts, Export, Undo/Redo, and editor-specific actions. Data stored: none. Edge cases: commands update when selection/read-only/dirty changes; disabled commands show a reason; palette works from text fields; Esc closes; Enter runs; `Cmd/Ctrl+K` always toggles the palette.
- **C4 Shortcut list.** A complete, grouped dialog/panel (shared, then editor-specific) with keys and labels; opened from the Shortcuts button, palette, or `?` when not typing. Data stored: none. Edge cases: macOS shows ⌘ and also accepts Ctrl in handlers; keys that only work in a focused region are labeled with that region; presenter keys stay listed under Slides.
- **C5 Settings.** Shared Settings popover with per-kind fields. Document: word wrap (default on), font size 12–24 (14), tab size 2/4/8 (2), autosave 5–300 s (15), trim trailing spaces on save (off). Slides: view-only theme (Paper), per-slide word limit 10–200 (40), autosave. Spreadsheet: font size 12–20 (13), autosave, number display (General, 0–4 decimals, thousands, percent), freeze header (off). Canvas: autosave, snap default (on), lock/snap grid stays 16 px. Data stored: typed JSON in existing `settings` key `editor.settings.<kind>`, validated in Rust and TS. Edge cases: invalid stored values fall back to defaults with a notice; changes apply immediately; settings never write to project files; reset-to-defaults action.
- **C6 Autosave/recovery.** Dirty edits mark the tab/header. A draft for `(container, window)` is written after 1.5 s idle and at least every autosave interval during continuous typing, and before an approved window close. On open, if a draft differs from disk, a banner shows its time and base file state; actions: Recover draft, Compare (opens conflict view), Discard draft. Recovered text is loaded as unsaved and the original base mtime/size are kept so Save detects disk changes. If disk changed since the draft base, both sides show in the conflict view rather than applying silently. Data stored: draft JSON under app data with base mtime/size, kind, path, project, window, time, content. Edge cases: draft equals disk → auto-clear; multiple window drafts → current window first, banner lists others; missing container/file → recover as new copy/recreate path; draft write failure → persistent warning, editing continues, never blocks text; container trashed → draft stays keyed by id and reappears after restore; Save/Discard clears only that window's draft.
- **C7 Version history.** History panel lists snapshots (time, size, revision, source save/restore) newest first, with a cap notice. Diff shows line additions/deletions and word-level changes inside changed lines; large diffs fall back to "diff too large" with metadata. Restore asks for confirmation, then restores through the safe-save path as a new version; history is never rewritten. Data stored: raw UTF-8 snapshot files under app data named by time, revision, and source. Caps and pruning follow §6.4 (prune oldest after a durable new snapshot; always keep the newest). Edge cases: snapshot unreadable/corrupt → error entry, no restore; restoring while disk changed → conflict view; restore of missing file → explicit recreate/copy choices; >2 MiB snapshots impossible through Save.
- **C8 Backup before overwrite.** Before replacing an existing readable regular file, its exact bytes go to a backup file under app data. History/activity notes that a backup was made. Data stored: raw `.bak` bytes; caps and pruning follow §6.4 (prune oldest after success). Edge cases: no existing file (new/missing/recreate) → no backup; backup copy fails → Save aborts, disk and draft unchanged; a rejected or conflicting save writes nothing and creates no backup; unreadable/oversized disk state cannot be overwritten, so it is never backed up.
- **C9 Read-only preview.** A toolbar toggle switches an editor to read-only: editing controls hidden/disabled, text selectable/copyable, find and scroll working, Present allowed for Slides, Save/Discard disabled, drafts not written, autosave paused. Split view exists in Document; other kinds keep their natural side-by-side pattern. Data stored: none (per-session view state). Edge cases: toggling read-only while editing finishes the draft edit and keeps text; switching back restores earlier unsaved text; missing/unreadable files open in the problem state, not read-only.
- **C10 Status bar.** Single bar with left position/selection and right context counts plus byte size and saved state/time. Examples: Document `Ln 12, Col 4`; Spreadsheet `B4` or `B4:D9`; Slides `Slide 3 of 12`; Canvas `2 nodes selected · 14 nodes · 21 links`; then words/reading time or sheet stats, bytes, `Saved 14:05`/`Unsaved · draft 14:06`. Data stored: none. Edge cases: empty/invalid files show `—`; unsaved state text remains after a failed save; timestamps use local time via locale format.
- **C11 Project references.** Shared "Insert reference" picker lists this project's tasks, milestones, containers, and projects (searchable). It inserts a Markdown link `[Label](ngw://task/<id>)` (types: `task`, `milestone`, `container`, `project`), escaping `]` and line breaks in labels. Preview/stage/grid/canvas resolve the label and make it clickable without navigating the WebView away. Clicking opens the target artifact tab (milestone gets a minimal artifact surface). Saving parses references in Rust and syncs `artifact_link` rows with `origin='content'`/`relation='references'`; manual links stay untouched. Data stored: text in the existing file + synced graph rows. Edge cases: target deleted/missing → label shows "Missing item", click shows a notice, text stays; duplicate references dedupe in links; malformed `ngw://` stays literal text; external links in Document stay non-navigating labels as today; shared local copy never fetches remote content.
- **C12 Duplicate/rename/move.** Create row actions plus palette commands. Duplicate: new container id, title `"<title> copy"`, collision-free `<stem>-2.ext`, exact bytes copied (regular file, limit 32 MiB), no links/drafts copied, initial version snapshot. Rename: title-only or title+file name; file rename uses new slug in the same folder with suffix on collision and preserves extension; missing file blocks file rename, not title rename; activity recorded. Move: target live project; copy to collision-free target path while preserving mtime where the OS permits; verify byte count; update row in a transaction; then trash source file; if trash fails, report the leftover source path and keep both (no loss); history/drafts stay with the container id. Edge cases: refusals for missing source, missing target root, read-only folder; linked references keep working because ids do not change; open editor in another window refreshes path/conflict on save.
- **C13 Trash/restore.** Delete: copy the exact source bytes into `editor/trash/<container-id>/<filename>` (temp + sync + rename, verify byte count) and write `.trash.json` (project, original path, title, kind, time); then soft-delete the row in a DB transaction; then remove the source file. On any failure, roll back what was written: if the copy or metadata fails, the row and source stay live; if the DB commit fails, remove the staged Trash copy and metadata and leave the source live; if only the final source removal fails, the row is trashed, the Trash copy is safe, and a notice reports the leftover source path (the next delete/restore handles the collision). Create gets a Trash tab listing deleted containers. Restore: validate the project root and choose the original path if free (DB + disk) or a collision-free suffix; copy Trash bytes to a temp sibling, sync, rename to the destination and verify; then clear `deleted_at`/update path and log activity in a DB transaction; then remove the Trash copy and `.trash.json`. If the bytes fail, the row stays trashed; if the DB commit fails, remove the newly restored file (report a leftover path if that fails) and keep the Trash copy. Missing trash bytes → metadata-only restore with a visible "File missing" state; missing project root → refuse and keep trashed. Legacy deletions (before this upgrade) have no trash record: listed as unavailable, no Restore. Data stored: trashed bytes + JSON + existing soft-delete columns. Edge cases: never overwrite; cross-volume copy + verify before any source removal; drafts persist; permanent removal is only through Finder.
- **C14 Search all containers.** Create has a search bar (minimum 2 characters); scope is the active project, or all projects with project names when none is active. Results show container title, kind, project, snippet, and up to 20 hits per container (100 total). Backend refreshes stale index entries by mtime/size (skips missing, binary, or >2 MiB files with a count notice), queries the encrypted FTS5 index, and returns match indexes. Frontend locates the match in the opened file (`line:col` for text, cell ref for CSV including quoted multiline cells, node/edge id and focus for canvas) and opens the container tab there. Data stored: FTS table + mtime/size metadata in cache DB. Edge cases: no results; index refresh failure shows an alert; file changed between search and open → resolve again by query or open at top with a notice; click opens read-only editor at match even without Save.
- **C15 Recent/pins/quick open.** Opening a container records it in recent (newest first, max 50 shown 10). Create shows Pinned and Recent groups; pin/unpin from row/editor. Quick open is the shell palette: live containers for the active project (all projects if none), pins first then recents then title; selecting opens the container tab. Data stored: `container_recent`, `container_pin` in cache DB. Edge cases: trashed containers excluded; deleted project items excluded; pin survives trash/restore but hidden while trashed; recent duplicates update time instead of adding rows.
- **C16 Activity log.** Each container tab opens an Activity panel with newest-first events (time, actor, action, detail). In-app events: created, saved, backup created, restored version, draft recovered/discarded, duplicated, renamed, moved, trashed, restored, exported, content references synced. External events: change detected on open/save/refresh (with before/after size and mtime), file missing, file reappeared. Data stored: `container_activity` (cap 500 rows per container, oldest pruned). Edge cases: external edit time is detection time; no OS identity; failed operations are logged only when they change state; activity for a trashed container remains visible after restore.
- **C17 Print/export.** Shared Export panel takes a destination folder (same pattern as existing export) and a format: Document HTML, Slides HTML deck, Spreadsheet HTML (all rows or current filtered/sorted view), Canvas SVG, or plain text copy (existing byte copy). Exports are self-contained, collision-free, never overwrite, and never modify the source. Print calls the WebView/system print dialog (`window.print()`/Tauri window print where available) with print CSS that hides app chrome; user can choose Save as PDF there. If print is unavailable in the host WebView, show a clear notice and direct the user to Export HTML. Data stored: exported files + activity entry. Edge cases: empty document/sheet/canvas exports a valid minimal file; dest folder missing → created like existing export; content >8 MiB refused with message; HTML escapes all text, no remote URLs/images, no raw HTML injection.
- **C18 Drag/drop.** Text drops from other apps insert at the cursor in Document source/Slides bullet inputs/Spreadsheet at the active cell/Canvas into the selected node title or link label; drop on empty Canvas adds one node using the dropped text joined to one line (blank text ignored). Slides drag reorder uses pointer events, not HTML5 drag. Files: dropping `.md`, `.csv`, or `.canvas` onto Create opens a preview dialog with name, kind guess, size, and parse validation; Confirm creates a new container from the exact previewed text (collision-free); invalid/oversized/binary files show a refusal with reason and no write. Data stored: new container/file for confirmed drops; text drops edit the open file as unsaved. Edge cases: drop on an unsupported target is ignored with a status hint; hidden/empty names rejected; native Tauri drop event support is verified in `tauri:dev`.
- **C19 Paste.** Text models normalize CRLF and lone CR to LF before insertion; trailing spaces are preserved by default (needed for Markdown hard breaks and code); opt-in trim on save. Limits: Document/Slides paste that would push text over 2 MiB is refused with the byte overage; Spreadsheet uses 50,000 TSV cells and expands rows/columns to fit; Canvas node title paste is single-line, edge label single-line; multi-line paste into Canvas creates no link and is flattened only where single-line fields require it, with a notice. Text beyond a single input's max length shows a message; nothing is truncated silently.

### 5.2 Document

- **D1 Toolbar.** Formatting toolbar keeps Paragraph/H1/H2/H3/Bulleted/Numbered/Task/Quote selector, Bold, Italic, Strikethrough, Inline code, Link, Code block, Table, and Rule, with labels, tooltips, and shortcuts. Toolbar actions replace the selection and focus returns to the source; read-only hides editing tools. Tab size (2/4/8) sets the spaces inserted when Tab is pressed in the focused source, and Esc releases focus so the next Tab moves to the next control (documented in Shortcuts); word wrap/font size apply to the source, preview keeps wrapping. Edge cases: empty selection inserts placeholder and selects it; toggling removes markers; multi-line selections apply per line; toolbar works in Split and Source, not Preview.
- **D2 Table helper.** When the caret is in a pipe table, the Table panel shows a grid of editable cells plus Add row below, Add column right, Delete row, Delete column, and alignment per column. It parses the pipe table with escaped `\|` support, pads short rows, and serializes back to a GFM-style pipe table inside the same source range; edits are undoable and go through `onChange`. Outside a table, Table inserts the two-column snippet. Edge cases: cells containing `|` are escaped; new rows get empty cells; deleting the last data row leaves the header and divider with no data rows; deleting a column keeps at least one column; malformed tables stay source text and the helper stays hidden.
- **D3 Task checkboxes.** Preview task items render a real checkbox button with the item text; clicking toggles `[ ]`/`[x]` on that exact source line, marks dirty, and is undoable. Read-only disables the checkbox. Edge cases: ordered/code/quoted tasks are not interactive; line numbers shift after edits so the preview rebuilds from source; checked markers accept `x`/`X` and serialize lowercase `x`; toggling while a draft is pending is one normal edit.
- **D4 Outline.** Outline panel lists headings with indentation; click jumps preview (source view switches to Split if needed) and places caret on the heading line in source. Rename action opens an inline input for that heading; Enter commits, Esc cancels; only the heading text on that line changes and heading level/markers are preserved. Edge cases: duplicate/empty headings allowed; renaming to empty gives `Untitled heading` in outline but source keeps `# ` (not auto-filled); the outline stays available in Source mode too; jumping moves the caret in the source; deep headings scroll into view.
- **D5 Find/statistics.** Uses shared C2 find/replace on source (not rendered preview) and the shared status bar for words, characters, lines, reading time, and bytes; Document footer keeps outline context only. Edge cases: prefilled Markdown markers excluded from word count as today; CRLF normalized on paste so stats stay stable.
- **D6 Focus.** Focus mode is shell-level full-window editing; Document hides outline/preview and uses the source pane at readable measure (or the active split pane if focus is toggled while in Preview, Preview gets the full width). Esc leaves Focus when no find bar/table input is open. Edge cases: leaving Focus preserves view mode and caret.
- **D7 Spell check.** Native browser spell check on prose inputs; respects the WebView/OS language setting; no data leaves the machine from app code. Edge cases: code/URLs may be flagged by the browser; no custom dictionary in scope; report if WebView disables spell check in `tauri:dev`.
- **D8 HTML export.** Export builds a standalone HTML document from parsed blocks/inline tokens with a title, print CSS, no scripts, no remote images (image syntax stays alt text), external links rendered as anchors only for http(s)/mailto, `ngw://` links rendered as plain labels with target ids in `data-ngw-ref`. Saved to destination with collision-free `<slug>.html`; source untouched. Edge cases: empty document exports a valid empty page; raw HTML stays escaped text; large export >8 MiB refused; task checkboxes render as disabled checkboxes; tables keep alignment.

### 5.3 Slides

- **S1 Navigator.** Filmstrip thumbnails, slide number, title label, selected state; for >60 slides render thumbnails near selection plus spacers (windowed) so DOM stays small. Edge cases: empty deck shows empty state with Add first slide; selecting with keyboard/arrow buttons updates stage and inspector; thumbnails use current view-only theme/layout.
- **S2 Duplicate/drag reorder.** Duplicate inserts a copy after the selected slide and selects it. Drag reorder starts from a thumbnail drag handle/pointer, shows a drop indicator between slides, and commits one undo step on drop; Escape cancels; Move up/down buttons and keyboard `Alt+Arrow` remain as accessible alternatives. Data stored: slide order in the outline. Edge cases: no-op drops add no undo step; an empty deck disables drag; selection follows the moved/duplicated slide; dragging is disabled in read-only mode.
- **S3 Present mode.** Full-window overlay from the selected slide with one slide at a time, counter `n / total`, progress, timer pause/reset, next-slide preview, arrow/Space/PageUp/PageDown/Home/End navigation, Esc exit, focus trap. Data stored: none (timer/session only). Edge cases: 0 slides disables Present; last/first slide buttons clamp; leave overlay returns to same selection; if F1 exists, current slide's notes show in a presenter-notes pane (hidden from audience stage).
- **S4 Notes (F1).** If approved: inspector gets a Notes textarea for each `##` slide (not the `# Deck` title); stage shows a small notes indicator, Presenter shows notes for the current slide, grid shows a notes marker. Saved as the `::: notes` block after the slide's bullets, before the next slide. Word-limit count ignores notes. Edge cases: blank notes remove the block; an exact `:::` line cannot be stored as note text (closes the block; documented limitation); indented `:::` is note text; nested flush-left `::: notes`, misplaced blocks, and duplicate blocks are refused with line numbers; files without notes unchanged.
- **S5 Grid view.** Toolbar switch Stage | Grid. Grid shows all slides as thumbnails in a responsive grid with slide number, title, bullet count, word count/limit badge; single click selects the card and stays in Grid; double-click or Enter opens that slide in Stage. Read-only grid still selectable. Edge cases: 200 slides render windowed/paged or virtualized; empty deck shows empty state; theme/layout choices apply to cards; word-limit warning shown as text + icon, not color alone.
- **S6 Word count/limit.** Counts whitespace-separated words in non-empty title + bullets (notes excluded); displays `words / limit` in inspector, filmstrip tooltip, grid badge, and status bar for selected slide. When count exceeds the Slides setting limit, show a non-blocking warning (`Over limit by N words`) in inspector/grid/status; export still allowed; no file data. Edge cases: limit change updates immediately; empty bullets ignored; long single words count as one; CJK text counted by whitespace may undercount — documented limitation, no silent change.
- **S7 HTML deck export.** Standalone `.html` with one `<section>` per slide in order, inline CSS, minimal inline JS for arrow/Space/Home/End/Esc and counter, hidden slides controlled by class; Print CSS reveals all slides with page breaks; no remote fonts/images/scripts; text escaped, internal refs resolved to labels. If F1 exists, notes are included in `<aside class="notes">` hidden on screen, toggled with `N`, and excluded from print by default. Saved collision-free as `<slug>.html`. Edge cases: empty deck exports an empty-state page; 200 slides remain static HTML; script-disabled browsers still show the first slide and print all slides; word limit not enforced.

### 5.4 Spreadsheet

- **P1 Formulas.** Keep tokenizer/parser/evaluator functions and transparent errors (`#DIV/0!`, `#VALUE!`, `#NAME?`, `#REF!`, `#CYCLE!`, `#ERROR!`). Extend A1 references to accept `$` anchors: `A1` (relative), `$A1` (absolute column), `A$1` (absolute row), `$A$1` (both); evaluation ignores `$`. Raw cell text stays in CSV; display shows evaluated value; formula bar shows raw. Edge cases: formulas over 4,096 chars, ranges over 20,000 cells, cycles, out-of-grid refs, unknown names all return the documented errors; `$` inside strings is literal; lowercase refs are accepted; rewriting preserves casing where possible; formula text is never reformatted on load.
- **P2 Sort/filter.** Toolbar Sort A→Z/Z→A on the active column (within the active data range, excluding a frozen/header row when freeze is on), with confirm showing affected rows; Filter opens a checklist/value search for the active column, hides non-matching rows in the view, shows `Filtered: N of M rows`, Clear filter. Filter is view-only and resets on reload; sort commits a new CSV row order with one undo step and rewrites formula references in all moved rows using the new reference rewriter: a reference to a moved cell follows that cell's new coordinates, and `$` markers are preserved. The sort confirmation states that formulas will be adjusted and that undo is available. Edge cases: duplicate/empty values keep stable order (equal keys keep original order); sorting can create `#CYCLE!` or `#REF!` if the adjusted references produce them — they show transparently and undo is available; while a filter is active editing, sort, and structural edits are disabled until Clear filter; sort/filter on an empty sheet is disabled; filtered view does not write CSV.
- **P3/P4 Selection/clipboard/TSV.** Keep click/Shift-click/drag selection, name box, formula bar, `Cmd/Ctrl+C` TSV copy of raw text, `Cmd/Ctrl+V` TSV paste at active cell, fill selection if pasted block size matches a selected rectangle (or anchor top-left otherwise), Delete clears selection, rows/cols auto-expand. CRLF/lone CR normalized to row breaks; quoted fields with tabs/newlines/quotes supported; >50,000 cells refused with line number and no partial paste; `Esc` cancels cell edit; read-only disables edits. Edge cases: copy of cells with formulas keeps raw formulas; paste over selection larger than block leaves remaining selected cells untouched; empty paste no-op.
- **P5 Fill/structural edits.** Fill down copies the top row of the selection (or active cell if single) into rows below within selection, rewriting relative refs per target row and keeping `$` anchors. Insert row opens choices above/below active; insert column left/right; delete active row/column with confirm when formulas exist. Row/col insert/delete rewrites refs in all formulas: shifted refs update; refs to deleted cells become `#REF!`; ranges shrink or expand to cover surviving cells (a range fully inside deleted cells becomes `#REF!`); operations are one undo step. Edge cases: header/frozen row is not special to structural edits; deleting the last row leaves an empty sheet; insert in an empty sheet creates one row/column; cycles after edits show `#CYCLE!`; only raw formulas are saved, never evaluated results.
- **P6 Totals/stats.** "Add totals row" appends a row with `SUM(<col><first>:<col><last>)` for each column with numeric data in the body (excluding header row if freeze is on or if the first row is all text), leaving non-numeric columns blank. Status bar shows active range stats plus active row/column stats (count, sum, average, min, max, non-empty count). Data stored: formulas in CSV cells only. Edge cases: empty/no numeric data disables totals; undo removes totals; totals row included in future fills/sorts like any row; errors excluded from numeric stats.
- **P7 Frozen header.** Toggle in Settings/toolbar; first row stays visible while scrolling body; header row scrolls horizontally with columns; view-only. If a filter is active, frozen row remains visible. Edge cases: empty sheet toggle disabled; sorting excludes frozen header? Sorting a column while freeze is on sorts data rows below the header and leaves row 1 fixed; insert above row 1 moves header (user action); frozen setting never saved to CSV.
- **P8 Find/replace and dedupe.** Find searches raw cell text (including formula text), reports cell refs and match count, navigate via Enter/Shift+Enter, replace one/all commits one undo step and re-evaluates. Remove duplicate rows compares full row arrays after CSV parse (case-sensitive exact values), keeps first, removes later duplicates, shows count, confirms, and is one undo step. Removed rows use the same reference rewriter as row deletes: surviving refs shift, refs to removed cells become `#REF!`. Edge cases: quoted CSV fields compare parsed values, not quoting bytes; no duplicates shows a notice; dedupe applies to all rows and is disabled while a filter is active; the confirmation states the count.
- **P9 Number display.** View-only per-editor setting: General, Fixed 0–4 decimals, Thousands separators, Percent (multiply numeric display by 100 with `%`, no rounding of stored value). Applies to numeric cells/formula results in grid, stats bar, and Spreadsheet HTML export; formula bar/raw copy/file keep raw text. Invalid numbers show raw text; errors unchanged. Edge cases: huge/exponent numbers format safely, non-finite results show error not `Infinity`; editing uses raw text; changing display adds no undo step/dirtiness.

### 5.5 Canvas

- **N1 Zoom/pan/fit.** Keep wheel pan, Cmd/Ctrl+wheel zoom around pointer, toolbar −/+/Fit, Fit on first open, minimap click-pan, pan by empty drag. Add keyboard `+`/`-`/`0` (zoom/fit) when viewport focused. View state only; never saved. Edge cases: empty canvas Fit resets to 100%; zoom clamped 0.4–2.5; fit capped 1.25; world bounds grow with nodes.
- **N2 Snap/guides.** Snap toggle rounds dragged/added/nudged positions to 16 px (existing); shift forces 16 px nudge. While dragging, show alignment guide lines when the dragged node's left/centre/right/top/middle/bottom matches another node within 4 px; releasing snaps to the guide if Snap is on, otherwise leaves free position (rounded). Guides are view-only. Edge cases: guides against locked nodes still show (locked nodes are alignment references); no guides when only one node; no coordinate change from guides alone; drag commit is one undo step.
- **N3 Multi-select/keyboard.** Shift/Cmd-click toggles nodes; dragging empty canvas draws a marquee and selects intersecting nodes on release (Shift adds); selected set can mix nodes only (links select via link list/inspector). Arrow keys nudge all selected nodes (step 1 px free, 16 px with Shift or Snap); Delete removes all selected nodes and touching links; `Cmd/Ctrl+D` duplicates all selected nodes. Esc clears selection/status, then second Esc reaches Focus exit. Edge cases: marquee over miniature/zoom converts screen→world; dragging any selected node moves the group; lock removes a node from movable/deletable set; selection prunes after undo/redo; empty marquee clears unless Shift.
- **N4 Duplicate/align/distribute/auto-layout.** Duplicate selection creates copies with fresh ids offset 32 px (snapped when Snap on), links between two duplicated nodes copied with fresh ids, links to outside nodes not copied. Align/distribute buttons act when 2+ (align) or 3+ (distribute) nodes selected; grid/snap respected. Auto-layout offers Horizontal, Vertical, Grid (4 columns default, configurable 2–8) and arranges selected nodes (or all when none selected) with consistent 40 px gaps, starting from selection/all bounds min; one undo step; does not change links. Edge cases: locked nodes stay fixed and are excluded from layout (notice if all locked); align/distribute with locked selected nodes ignores locked; auto-layout ignores view zoom/pan; reversed links preserved.
- **N5 Link drag.** Keep handle drag-to-connect; larger hit target, ghost line valid/invalid styling, release on node creates link (label optional afterwards); reverse links allowed; duplicate/self links refused. Works from the selected node even in a multi-selection (primary node). Edge cases: Esc/pointer cancel removes ghost; dropping on empty cancels; locked nodes cannot start or receive new links (invalid ghost styling plus "locked" hint); missing node prunes form endpoints.
- **N6 Styles (F2).** If approved: inspector gets Shape (rounded/pill/note/plain), Node colour (default/accent/quiet/alert), Link style (solid/dashed/dotted), Link colour. Defaults are omitted from saved JSON; changing a value writes the optional field; changing back to default removes it. Stage uses token-based classes (no raw colors); edges pattern via SVG dash arrays; shapes fit the same 160×46 hit box. Edge cases: files without fields unchanged; unknown values refused with line/column; colour never conveys meaning alone (shape/label also); export SVG maps styles to shapes/patterns/system colours; read-only disables style controls.
- **N7 Minimap.** Keep minimap with viewport rectangle and click-to-pan; add `aria-label="Canvas minimap"`, show selection; minimap always renders all nodes scaled to fit. The main world renders all nodes at up to 200 nodes and, above 200 nodes, renders only nodes and edges that intersect the viewport plus a 10% margin. Edge cases: hidden when empty; click at edge clamps view; scales with huge coordinates; selection outside the viewport stays visible in the minimap.
- **N8 Node search.** In-canvas find bar finds/replaces node titles and edge labels; matches list with kind (Node/Link), selects and centres the matched object on Enter/Next, shows `n of m`; replace one/all updates titles/labels as one undo step (replace all) or per action; case option. Edge cases: replacing a node title with empty shows `Untitled` display but keeps empty title; edge labels can be empty; links to missing nodes not possible in valid files; no matches disables replace; search doesn't alter view zoom.
- **N9 Object lock.** Lock/unlock selected nodes and links via inspector/palette; locked nodes show a lock badge and `aria-label` includes "locked"; locked objects cannot be dragged, nudged, deleted, styled, or edited (title/label read-only) until unlocked. A locked node cannot start or receive new links; existing links can be removed unless the link itself is locked. App-local state: keyed by container id + object id, stored in `editor/locks.json` under app data. Stale ids for removed objects are pruned when the container opens or saves. Edge cases: locking is view state, so it is not undoable and does not dirty the file; moving a container keeps its id and lock; other machines do not see the lock.
- **N10 SVG export.** Standalone SVG sized to padded node bounds, background pattern optional off, nodes drawn as rects (rounded/pill/note/plain if F2); titles wrap with `<text><tspan>` inside the box and the full title is in `<title>`; edges are border-to-border with an arrow marker and labels have a background; uses system colours (`CanvasText`, `LinkText`, `GrayText`), dash arrays for styles, no scripts/remote refs. Collision-free `<slug>.svg`; source untouched. Edge cases: empty canvas exports valid empty SVG with message text; huge canvases >5,000 nodes refused with message; XML escaping for titles/labels; missing node edges skipped (invalid files never load).

### 5.6 Conditional format-extension specs

- **F1 Speaker notes.** Covered in S4 and §4. Pure model additions: parse `::: notes` blocks, serialize, set/get notes, refuse malformed/duplicate/misplaced blocks with line numbers, notes word count separate. Stored inside outline between slide bullets and next slide. Presenter pane toggle; HTML deck includes hidden notes. Tests: round-trip, CRLF, indentation, `:::` in text, empty notes removal, old files unchanged, old-format strictness (unknown fences refused), export. Owner acceptance: add note, save, reload, present, export HTML, open in browser.
- **F2 Canvas styles.** Covered in N6 and §4. Pure model additions: optional field validation, defaults, omit-default serializer, style setters, XML/SVG mapping. Stored in node/edge JSON fields. Tests: strict type/value checks, defaults/omit round-trip, styles preserved through move/align/duplicate/undo, old files unchanged, line/column errors, SVG output. Owner acceptance: style node/link, save, reload, inspect JSON, export SVG, open SVG in browser/Preview.

---

## 6. Architecture

### 6.1 Frontend structure

- **Shell integration.** Containers become a workspace tab entity (`entity_type: "container"`). `ArtifactSurface` renders the Create studio's exported `ContainerEditor` for container tabs; Create's Edit and library actions call `openArtifact`. No studio imports another studio. Workspace context gains a shell-neutral **editor command registry** and **dirty-tab guard registry**: the active editor registers palette commands and a close guard; `closeTab` asks the guard, which opens the shared Save/Discard/Cancel dialog.
- **Shared UI in `studios/create/`:** `EditorFrame.tsx` (header, toolbar slots, notice/error region, banners, status bar), `EditorDialog.tsx`, `ConflictView.tsx`, `HistoryPanel.tsx`, `ActivityPanel.tsx`, `EditorSettingsPanel.tsx`, `ReferencePicker.tsx`, `ExportPanel.tsx`, `FindBar.tsx`, `StatusBar.tsx`. Split large components while working in them: `CanvasNode`/`CanvasInspector` from `CanvasEditor`, `SlidesGrid`/`SlidesPresenter` from `SlidesEditor`, `SpreadsheetGrid` from `SpreadsheetEditor`.
- **Pure TypeScript modules (all tested with Vitest):**

| Module | Responsibility |
|---|---|
| `editor-history.ts` extend | Structured history plus `TextSnapshot {text, selectionStart, selectionEnd}` for Document. |
| `editor-settings.ts` | Per-kind defaults, ranges, labels, validation and JSON parse/serialize; mirrors Rust rules. |
| `editor-input.ts` | CRLF/CR→LF, trailing-space policy, large-paste guards, line/column helpers, single-line flattening. |
| `editor-find.ts` | Shared literal matcher (case option, wrap, next/previous, replace one/all) and per-kind match locations. |
| `editor-status.ts` | Position/selection labels, word/reading-time text, bytes, saved/draft time labels. |
| `editor-commands.ts` | Command descriptors, enablement, shortcut labels, palette filtering, dirty-close decisions. |
| `editor-session.ts` | Draft recovery choices, conflict action availability, read-only transitions, autosave scheduling rules. |
| `editor-diff.ts` | Bounded line diff with prefix/suffix trim, edit-distance cap, word diff inside changed lines, "too large" result. |
| `editor-references.ts` | Parse/serialize/escape `ngw://` Markdown links, label resolution, missing targets, click mapping. |
| `editor-search-location.ts` | Map kind + text + query + match index to line/col, cell ref, slide line, or node/edge id. |
| `markdown-model.ts` extend | Table helper ops, task toggle, heading rename, table-aware stats. |
| `markdown-html.ts` | Standalone Document HTML export with escaping and print CSS. |
| `slides-model.ts` extend | Move to index, word count/limit, find/replace over deck strings; F1 notes if approved. |
| `slides-html.ts` | Standalone slide deck HTML/CSS/JS and print CSS; notes included if F1. |
| `formula-model.ts` extend | `$` anchors, reference rewriter for insert/delete/fill/sort, `#REF!` on deleted targets. |
| `csv-model.ts` extend | Fill down, insert at index, sort mapping, filter, dedupe, row/column stats, find/replace, number display, table HTML model. |
| `spreadsheet-html.ts` | Static safe HTML table from displayed rows/values. |
| `canvas-model.ts` extend | Marquee selection, group move/duplicate, align/distribute/grid layout, guides, search/replace, lock helpers, bounds/culling, SVG builder; optional F2 styles. |
| `canvas-svg.ts` | Standalone SVG export with system colours/patterns and XML escaping. |

- **Large-file work.** Use `useDeferredValue`/`startTransition` for previews/outline, sort/filter, word counts, and search; window DOM rows/slides/preview blocks (Document ±20 blocks, Slides ±10 items, Spreadsheet visible rows ±20 / columns ±5; Canvas culls viewport when >200 nodes). If a measured target fails, move pure parse/evaluate/sort/diff into a platform Web Worker (`Worker` API, no dependency) using the same pure modules.

### 6.2 Backend layers and commands

Keep commands → services → repositories. Services own validation, transactions, and coordination. Existing `files.rs` stays the only module that touches project files; `editor_store.rs` is the only module that touches app-data editor folders and never accepts raw frontend paths. Repositories own SQL. Pure Rust modules do no I/O. `editor_workspace.rs` is the sole owner of every save path that writes editor content into a container file: normal save, overwrite, recreate, save-as-copy, and restore version. `create_studio.rs` owns reads/opening and container CRUD (create, duplicate, rename, move, trash, restore), and the `save_container_content` command delegates to `editor_workspace`.

| Layer | Modules |
|---|---|
| Pure Rust | `containers.rs` extensions (rename/trash/duplicate path plans), `editor_plan.rs` (pure name, collision, cap, and snapshot-name planning), `editor_settings.rs` (typed ranges/defaults), `editor_refs.rs` (`ngw://` parser/validation), `search.rs` extensions. |
| Services | `create_studio.rs` (existing CRUD, open/read orchestration, duplicate/rename/move/trash/restore, export/import), new `editor_workspace.rs` (save sequence owner: drafts, snapshots, backups, save-conflict outcomes, versions, restore, copy/recreate/overwrite, activity), new `editor_library.rs` (recent, pins, library; separate module, not folded), new `container_search.rs` (index refresh + query), `files.rs` (atomic text write, copy/verify, trash/collision helpers, stat, size caps), `editor_store.rs` (app-data file I/O for drafts, snapshots, backups, Trash, locks). |
| Repositories | Extend `repositories.rs` (no separate editor repository file): container lookups/path/project updates, activity, recent, pins, link sync by origin, settings get/set, search metadata. |
| Commands | Thin adapters in `commands/mod.rs`, registered in `lib.rs`; every mutation emits `workspace-changed`. |

**Changed commands:**

| Command | Change |
|---|---|
| `read_container_content` | Same payload (content, mtime, size, revision). Also detects/logs an `external_change` or `file_missing` row once per distinct disk state. |
| `save_container_content` | Delegates to `editor_workspace`; returns `SaveOutcome`; accepts `expectedSize` and `windowLabel`; checks mtime **and** size; a missing expected file is a conflict, not a silent recreate; follows the §6.5 save order. |
| `delete_container` | Moves bytes to app-managed Trash and writes `.trash.json`; returns the trash path. |

**New commands:**

| Area | Commands |
|---|---|
| Settings | `get_editor_settings(kind)`, `set_editor_settings(kind, settings)` |
| Drafts | `save_container_draft(containerId, windowLabel, content, baseMtime, baseSize)`, `list_container_drafts(containerId)`, `read_container_draft(containerId, windowLabel)`, `discard_container_draft(containerId, windowLabel)` |
| Conflict/save | `get_container_disk_state(containerId)`, `save_container_content_as_copy(containerId, content, windowLabel)`, `overwrite_container_content(containerId, content, seenMtime, seenSize, windowLabel)`, `recreate_container_content(containerId, content, windowLabel)` |
| History | `list_container_versions(containerId)`, `read_container_version(containerId, versionId)`, `restore_container_version(containerId, versionId, expectedMtime, expectedSize, windowLabel)` |
| Activity | `list_container_activity(containerId, limit?)` |
| Library/trash | `duplicate_container(id)`, `rename_container(id, title, renameFile)`, `move_container(id, targetProjectId)`, `list_trashed_containers(projectId?)`, `restore_container(id)` |
| Recent/pins/quick open | `record_container_opened(id)`, `set_container_pinned(id, pinned)`, `list_container_library(projectId?)` |
| Search | `search_containers(projectId?, query)` (auto-refreshes stale index), `refresh_container_search(projectId?)` |
| Export/import | `export_rendered_container(id, format, destDir, content)`, `inspect_dropped_file(path)`, `create_container_from_text(projectId, kind, title, content)` |

Existing `DbState` mutex serializes in-app commands, so saves in two windows cannot race each other; external processes are handled by conflict checks. Pure helpers in `commands` stay out of scope; no `invoke` outside `core-api/client.ts`.

**`SaveOutcome` wire shape:**

```text
SaveOutcome = { status: "saved", content: ContainerContent }
            | { status: "conflict", conflict: ContainerConflict }
ContainerConflict = { reason: "changed" | "missing" | "unreadable" | "too_large",
                      expectedMtime, expectedSize, disk: ContainerDiskState }
ContainerDiskState = { exists, mtime, sizeBytes, content: string | null, readError: string | null }
```

All resolution commands return `SaveOutcome`, so a second external change during resolution produces another conflict.

### 6.3 Schema migrations (forward-only, safety copy before upgrade, migration tests)

| Migration | Slice | Change |
|---|---|---|
| `0009_container_activity.sql` | E3 | `container_activity(id TEXT PK, container_id TEXT NOT NULL REFERENCES container(id), project_id TEXT NOT NULL, kind TEXT NOT NULL, actor TEXT NOT NULL CHECK(actor IN ('app','external','system')), detail TEXT NOT NULL DEFAULT '', version_id TEXT, window_label TEXT, created_at INTEGER NOT NULL)` + index `(container_id, created_at DESC)`. |
| `0010_container_library.sql` | E8 | `container_recent(container_id TEXT PK REFERENCES container(id), last_opened_at INTEGER NOT NULL, open_count INTEGER NOT NULL DEFAULT 1, window_label TEXT)` + index; `container_pin(container_id TEXT PK REFERENCES container(id), pinned_at INTEGER NOT NULL)`. |
| `0011_container_search.sql` | E9 | `container_search_meta(container_id TEXT PK REFERENCES container(id), mtime INTEGER NOT NULL, size_bytes INTEGER NOT NULL, indexed_at INTEGER NOT NULL)`; FTS5 `container_search_fts(container_id UNINDEXED, title, body)`. |
| `0012_artifact_link_origin.sql` | E10 | `ALTER TABLE artifact_link ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual'`; content links use `origin='content'`, `relation='references'`; existing/manual links untouched. |

Drafts, snapshots, backups, Trash, and canvas locks are file-based under app data (no migration). `LATEST_SCHEMA_VERSION` increments; `tests/persistence.rs` adds v8→latest migration coverage for each table/column and verifies existing projects/tasks/containers survive.

### 6.4 Storage paths under app data

Root is Tauri `app_data_dir` (macOS `~/Library/Application Support/NgWorkbench/`). Rust resolves and creates directories; the frontend never supplies a path that is joined to this root. Container/project ids and window labels are validated before path use. All writes use a hidden sibling temp file, sync, and rename; listing validates plain names inside the container directory.

| Data | Path | Format / cap |
|---|---|---|
| Cache DB | `ngworkbench-cache.db` (existing) | SQLCipher; settings, activity, recent, pins, search index, links. |
| Drafts | `editor/drafts/<container-id>/<window-label>.json` | Self-describing JSON: version, container/project/kind/path, window, baseMtime, baseSize, savedAt, content. One per container+window, ≤2 MiB; atomic replace. |
| Versions | `editor/history/<container-id>/<savedAtMs>-r<revision>-<source>.snapshot` | Raw UTF-8 saved version; source `save`/`restore`/`duplicate`; ≤2 MiB; 50 versions / 32 MiB cap; newest kept. |
| Backups | `editor/backups/<container-id>/<timeMs>-r<revision>.bak` | Exact bytes replaced by Save (may be non-UTF-8/oversized); 10 backups / 20 MiB cap. |
| App Trash | `editor/trash/<container-id>/<filename>` + `.trash.json` | Original bytes + metadata (container, project, kind, title, originalRelativePath, trashedAt, fileName). Never overwritten. |
| Canvas locks | `editor/locks.json` | Map containerId → locked node/edge ids; pruned on open/save; never in `.canvas`. |
| Rendered exports | User-chosen destination folder | HTML/SVG, collision-free `<slug>.html`/`<slug>.svg`; source untouched. |

Drafts/history/backups/Trash sit outside the project tree and cache DB, so restoring an old DB backup does not erase them. They are plain files under the user's app-data folder (same exposure class as plain project files); the cache DB stays encrypted. **Caps (defined here once):** versions 50 / 32 MiB per container; backups 10 / 20 MiB per container; activity 500 rows per container; recent 50 rows (10 shown); global versions + backups quota 512 MiB. Pruning runs after a successful save, oldest first; it never removes active drafts or the newest version. If pruning cannot meet a cap (for example a permissions error), the save stays successful and a notice reports the overage. This does not relax mandatory writes: if the new backup (§6.5 step 3) or snapshot cannot be written, the save aborts or keeps the draft as defined in §6.5.

### 6.5 Safe save sequence, conflicts, and recovery

All steps run under the command lock. External processes can still change the file between the final stat and rename; the immediate pre-rename stat narrows that window, and the residual filesystem race is accepted and recorded.

1. Load live container/project; validate content ≤2 MiB; resolve target under root.
2. Inspect disk: if expected mtime/size are known and target is missing → conflict `missing`; if mtime or size differs → conflict `changed` with disk snapshot (read content if ≤2 MiB valid UTF-8, else `unreadable`/`too_large`). A rejected/conflicting save writes nothing and creates no backup. **No silent recreate.**
3. **Backup:** when replacing an existing readable regular file, copy its exact bytes to a new backup file (temp + sync + rename); abort on failure with disk and draft unchanged. Unreadable/oversized disk state is never overwritten (conflict view disables it), so it is never backed up.
4. **Prepare snapshot:** write the new saved content to a snapshot temp file named for the next revision (`r<revision+1>`) and sync; abort on failure with the project file unchanged. History lists snapshots only for revisions ≤ the container's DB revision, so an unfinished snapshot is never shown.
5. **Replace target:** write new content to a hidden sibling temp, sync, re-stat target against expected mtime/size, rename over target, sync directory where supported. On failure remove temp; project file, draft, and DB stay unchanged (the harmless backup/snapshot temp may remain for pruning).
6. **Finalize snapshot and commit:** rename the snapshot temp to its final name, then run the DB transaction that bumps revision/updated_at, inserts `saved` activity, validates and syncs content references, and commits. If the DB transaction or snapshot finalize fails after the target rename, keep the draft and return an error: the file has the new text, the backup protects the old text, the draft still protects the new text, and next open detects disk content. Unreferenced higher-revision snapshot files are cleaned on the next save/open and are never listed.
7. On success clear the caller window's draft and return `saved` with new mtime/size/revision; prune old history/backups per §6.4.

- **Drafts** never touch project files. Validate live container, ≤2 MiB, names; write atomically. If disk changed since the draft base, keep the draft and mark it stale; never discard it.
- **Conflict view:** read-only panes `Your version (unsaved)` and `File on disk` (or metadata/reason pane), base vs disk mtime/size. Actions: Keep editing, Reload from disk (confirm discard local + draft), Save mine as copy (always), Overwrite file (two-step confirm; readable changed disk only), Recreate file (missing only). Conflict view opens from Save, draft Compare, and version restore.
- **Recovery:** on open read disk + drafts. No draft → normal. Draft equals disk → auto-clear. Draft differs → banner with time and base state; Recover (load as unsaved, keep original base mtime/size), Compare (conflict view with draft as local), Discard. If disk changed since draft base, never auto-apply.
- **Restore version** goes through the same safe-save steps using the disk state when history was loaded; mismatch returns conflict. Restored content becomes a new snapshot with source `restore`.
- **Save as copy** creates a new container (new id, `<title> copy`, collision-free same folder, create_new), writes local text, inserts row + first snapshot/activity, clears the original window's draft; original disk file is untouched. UI switches to the copy tab.
- **Overwrite** re-checks `seenMtime`/`seenSize` from the loaded conflict view, backs up current readable bytes, writes, snapshots, clears draft, returns saved or a fresh conflict.
- **Recreate** only when disk is missing and the user confirms; writes with expected absence, snapshots, clears draft.
- **Startup/close guard:** Tauri window close-requested guard plus `beforeunload`. Autosave writes after 1.5 s idle and at least every configured interval (5–300 s), and flushes before an approved close.

### 6.6 Search, references, library, exports, input

- **Search service:** on query, refresh index for the scope: list live containers, stat files, compare `container_search_meta`; re-read changed files (≤2 MiB valid UTF-8), replace FTS rows, update meta. Missing/unreadable/oversized files are skipped and counted in a `skippedCount` returned with hits. Query uses quoted FTS tokens (same tokenizer as `search.rs`), limit 100 hits; each hit returns up to 20 literal match indexes + snippets. Saves/renames/moves/trash/restore invalidate meta. Frontend locates via `editor-search-location.ts`, opens the container tab with `pendingLocation`; the editor selects/scrolls/focuses it; if no longer present, opens top with a notice.
- **References:** saving parses `ngw://` links in Rust (`editor_refs.rs`), validates live target type/id, deletes this container's `origin='content'` rows, inserts deduped rows (`relation='references'`) in the save transaction. Deleted targets leave the link row; UI shows "Missing item"; text stays. Manual links untouched. Exports render labels only.
- **Library/trash:** recent upsert increments count; pins have no user field. Trashed rows keep drafts/history. Delete and restore use the copy-verify → DB transaction → remove-source order with rollback in §5.1 C13; delete reports a leftover source path if only the final removal fails; restore refuses when the project root is missing, uses a collision-free suffix when occupied, and supports metadata-only restore when trash bytes are missing. Pre-upgrade trashed rows lack `.trash.json` and return `recoverable: false` (no Restore button).
- **Activity detection:** on open, compare disk mtime/size with the latest saved activity; append `external_change` (actor `external`) or `file_missing` once per distinct disk state. Time is detection time.
- **Rendered export:** frontend validates/builds export text (≤8 MiB); backend verifies live container and format-kind match (`document|slides|spreadsheet → html`, `canvas → svg`; byte copy uses `export_container`), checks size/UTF-8, writes collision-free `<slug>.<ext>` in the chosen destination with create_new, logs `exported`. Source untouched.
- **Dropped files:** `inspect_dropped_file` reads an explicit dropped path with ≤2 MiB UTF-8 cap (same trust class as existing `import_file`), returns name + text; frontend guesses kind and validates with the pure parser; confirm calls `create_container_from_text`, which validates kind/title/size and writes collision-free. Invalid preview writes nothing.

### 6.7 Performance targets and measurement

| Editor | Target input | Response targets | Measurement |
|---|---|---|---|
| Document | 1 MiB / 20,000 lines | Open + first render ≤1.5 s; keystroke p95 ≤50 ms; preview/outline refresh ≤300 ms | Pure benches (parse/outline/stats) + `tauri:dev` fixture typing |
| Slides | 200 slides × 10 bullets | Open ≤1 s; slide switch ≤50 ms; grid open ≤300 ms | Pure parse/serialize benches + fixture navigation |
| Spreadsheet | 2 MiB CSV, 20,000 rows × up to 50 columns, ≤10,000 formula cells | Open ≤2 s; navigation/typing p95 ≤50 ms; sort/filter ≤500 ms with progress status | Pure parse/evaluate/sort/fill benches + fixture scroll/edit |
| Canvas | 500 nodes / 1,500 edges | Open/fit ≤500 ms; pan/zoom/drag p95 ≤50 ms; SVG export ≤500 ms | Pure viewport/SVG benches + fixture pan/zoom |
| Diff | two 2 MiB versions | ≤500 ms or bounded "too large" result | Pure diff bench |
| Search | 100 containers × 2 MiB worst case | Typical project search ≤1 s; refresh bounded by changed files | Rust service test with generous bound + `tauri:dev` search |

Baselines are recorded on this Intel Mac in **Vitest bench** files (`*.bench.ts`, run with existing `npx vitest bench`) and in `progress.md`. `tauri:dev` checks are manual because the session is headless. Correctness tests do not assert timings. If a target fails: deferred parsing/windowing first, then a platform Web Worker, then record before/after numbers. Inputs stay capped at 2 MiB; DOM windowing caps are fixed in §6.1.

### 6.8 Accessibility and UX contract

- All controls are real buttons/inputs with labels; icon-only buttons carry `aria-label`. Dialogs trap Tab, restore focus, close on Esc unless a nested edit consumes Esc first. `:focus-visible` rings use tokens.
- Spreadsheet grid: `role="grid"`, row/column headers, row/col indexes and selection in accessible names, `aria-selected`, `aria-rowcount`/`aria-colcount`, polite live region announcing the active cell. Canvas nodes: focusable in DOM order, descriptive names (`Node <title>, locked, selected`), arrows move, Enter selects, Tab cycles nodes; links are reachable through the link list/inspector; minimap has a label.
- Notices use `role="status"`; errors/conflicts use `role="alert"`; focus moves to conflict/recovery banners on appearance; no color-only meaning (dirty dot + text, warnings + icon/text). Reduced-motion media query removes non-essential animation.

---

## 7. Compatibility and recovery

- **Existing files.** All current valid Markdown, outlines, CSV, and canvas JSON open unchanged. New behavior is derived (views, exports) or content-level (tables, checkboxes, refs, `$` formulas). Without F1/F2, every existing file round-trips with the same schema. With F1/F2, old files round-trip without gaining fields. Editing normalizes only what current serializers already normalize (CSV quoting/LF, slide trimming, canvas pretty JSON).
- **Older builds and future files.** With F1/F2, files using the new syntax/fields are refused by older builds with a line number and write nothing. Unknown fields are always refused. No automatic downgrade or conversion.
- **Database upgrade.** Migrations 0009–0012 are additive and use the existing safety copy. Existing containers, links, and settings persist. Pre-upgrade deleted containers have no `.trash.json`; they appear in Trash as `recoverable: false` with no Restore action.
- **Missing files.** List shows `File missing`; open shows a problem state with Try again and a draft option when a draft exists. Save on a file deleted after open returns conflict `missing`; only explicit Recreate or Save as copy writes. A missing file with a draft offers Recreate or Save as copy, never auto-write.
- **Size limit (2 MiB).** Read refuses oversize or non-UTF-8 files without guessing; Open external and byte export still work. Save/draft reject content over 2 MiB with the byte overage, keep text in memory, show a persistent alert, and pause autosave instead of truncating. A paste that would exceed the limit is refused before insertion with the overage. Backups/history content is ≤2 MiB; raw backups may hold larger existing bytes, but overwrite stays disabled for oversized/unreadable disk.
- **Invalid format.** Parsers return `{ok:false, error, line}` (canvas adds line:column from the JSON error position); editors show `EditorProblem` with the line and advice to Open external/Reload. Save stays disabled and `onChange` is never called. No silent repair.
- **Unsaved work/recovery.** Debounced draft + interval draft + approved-close flush; Tauri close-requested guard and `beforeunload`. After crash/reload the next open shows applicable drafts; Recover/Compare/Discard are explicit. A failed save keeps text, draft, and error. A failed snapshot/DB commit after file rename keeps the draft. Discard asks for confirmation.
- **Conflict resolution.** Two-sided pane; overwrite is two-step and backs up first; unreadable/oversized disk cannot be overwritten; save-as-copy always preserves local work; a change during resolution returns a fresh conflict. Drafts are per window; a second window save produces a conflict for the first, never a silent overwrite. Residual external race between the final stat and rename is documented in §6.5.
- **Caps and pruning.** Caps and quota are defined once in §6.4. Pruning runs only after a successful save, oldest first; it never prunes drafts or the newest version. If pruning cannot meet a cap, the save stays successful and a notice reports the overage; mandatory backup/snapshot write failures still abort the save or keep the draft per §6.5.
- **Trash recovery.** App Trash is under app data; restore never overwrites (suffix on collision); missing bytes allow metadata-only restore with a visible missing-file state; a missing project root refuses restore and keeps the trashed entry; removing trash files is outside the app.

---

## 8. Slices in build order

Execution order: **E1 → E2 → E3 → E4 → E5 → E6 → E7 → E8 → E9 → E10 → E11 → E12 → [F1 if approved] → E13 → E14 → E15 → [F2 if approved] → E16 → E17 → E18 → E19 → one final independent audit round (after the last slice, then fix worthwhile findings and re-check).** Each slice gets pure tests, backend tests where Rust changes, all four gates (`cargo test`, `cargo check --all-targets`, `npx vitest run`, `npm run build`), a real-numbers checkpoint in `progress.md`, and an update to `docs/EDITOR-USAGE.md` (created in E1). F1 and F2 are approved by the owner (2026-12-30) and are included in the order.

**E1 — Container tabs and shared editor frame.** Depends: none.
- Build: container tab entity in workspace/ArtifactSurface/Inspector; shared `EditorFrame`, dialog, notice/error regions, status bar, empty states; refactor all four editors' headers; workspace dirty-tab guard registry and close dialog; Create Edit opens a tab; `docs/EDITOR-USAGE.md` skeleton.
- Tests: pure `editor-status.ts`, dirty-close decision tests, workspace state tests for container tabs, existing create tests.
- Acceptance (`tauri:dev`): open each kind from Create; each opens as a tab with the same button order/wording; closing a dirty tab shows Save/Discard/Cancel and Cancel keeps it open; status bar shows line/cell/slide, bytes, and saved time.

**E2 — Per-editor settings.** Depends: E1.
- Build: `core/editor_settings.rs` + settings repository get/set + two commands; shared Settings panel; apply word wrap, font size, tab size, autosave interval, Slides theme/word limit, Spreadsheet font/number display/freeze default, Canvas snap default; reset defaults.
- Tests: Rust range/default/round-trip tests + DB tests; TS `editor-settings.test.ts` (validation, fallback, formatting); existing settings table migration untouched.
- Acceptance: change Document font/wrap/tab and Slides theme/limit; edits apply immediately and survive app restart; project file bytes unchanged; invalid stored JSON falls back with notice (can be checked by DB test and visible by resetting).

**E3 — Drafts, autosave, recovery.** Depends: E1, E2.
- Build: migration 0009 activity table; `editor_store.rs` draft read/write/list/discard; draft commands; autosave schedule + window close guard; dirty marker; recovery banner with Recover/Compare/Discard; draft activity rows; multi-window per-window drafts.
- Tests: Rust draft atomic write/read/discard/window isolation/stale-base/size cap/name safety/activity tests; TS `editor-session.ts` scheduling/recovery-choice tests; `editor-input.ts` helpers.
- Acceptance: type, wait for autosave notice, force-quit app, reopen container → banner with draft time; Recover restores text as unsaved; Discard removes banner; open same container in a second window → separate draft notice; after Save no recovery banner.

**E4 — Safe save, backup, conflict view.** Depends: E1, E3.
- Build: `SaveOutcome`; expected-size check; missing-file conflict; backup before overwrite; snapshot write; activity for save/external/missing; commands for disk state, save-as-copy, overwrite (two-step), recreate; shared `ConflictView`; Tab-accessible panes/actions; failed-save notice keeps text.
- Tests: Rust tests for mtime+size conflict, missing file no longer recreated silently, same-size mtime change, backup bytes, backup failure abort, snapshot temp failure abort before target change, target rename failure leaves file/draft/DB intact, DB commit failure after rename keeps draft and hides uncommitted snapshot, conflict creates no backup, overwrite stale-seen conflict, save-copy no overwrite, recreate, unreadable/oversized overwrite refusal, draft kept on failure; TS conflict-action availability tests.
- Acceptance: open Document, edit and save it in an external app, then Save here → conflict view shows both sides; Save mine as copy creates a new container and leaves the disk file; repeat, Overwrite with two-step confirm; delete file externally, Save → missing view with Recreate/Save copy; Cancel/Keep editing keeps unsaved text.

**E5 — Version history, diff, restore, activity UI.** Depends: E3, E4.
- Build: snapshot listing/reading/restore commands; prune cap; `editor-diff.ts`; History panel (list, diff, restore) and Activity panel; restore conflict handling; backup/restore activity display.
- Tests: Rust snapshot naming/order/cap/prune-non-newest/missing-file/restore-through-safe-save/activity query tests; TS `editor-diff.test.ts` (prefix/suffix trim, word diff, edit cap, too-large, CRLF); history formatting helpers.
- Acceptance: make two saves, open History → two snapshots; diff shows changed lines; Restore older version with confirm → file content updates and a new snapshot appears; Activity tab lists saves/restore/external/backups with times.

**E6 — Palette commands, shortcut sheet, read-only, focus.** Depends: E1, E2.
- Build: workspace command registry; editor commands in palette; complete Shortcuts sheet (button/palette/`?`); shared Read-only toggle; shell-level Focus mode hiding sidebar/tabs/inspector/editor chrome; per-editor shortcut metadata; read-only pause of drafts/Save.
- Tests: TS `editor-commands.ts` enablement/filtering/close decisions; shortcut metadata completeness; shell workspace tests for command registry/close guard.
- Acceptance: `Cmd/Ctrl+K` lists editor commands and runs Save/Find/Focus/Read-only; Shortcuts lists shared + current editor keys; Focus hides all chrome and Esc exits; Read-only disables edits/Save and hides edit tools; switching back restores unsaved text.

**E7 — Duplicate, rename, move, app Trash and restore.** Depends: E1, E3.
- Build: backend duplicate/rename/move/trash/restore service + commands; `.trash.json`; Trash view and Create row actions; dirty-open-stack guard note (backend cannot see other windows; drafts keyed by id survive); activity rows.
- Tests: Rust tests for duplicate copy/suffix/no-links/history, rename title-only/file/slug/suffix/missing-file/collision/rollback, move cross-root copy/verify/source-trash/source-trash-failure notice, trash copy/metadata/DB/remove order with injected failure at each step (copy fails, metadata fails, DB commit fails, source removal fails → row trashed + notice + Trash copy safe) and no-overwrite, restore copy/DB/cleanup order with injected failure (copy fails, DB fails → row stays trashed + Trash copy intact, cleanup fails) and collision-free suffix, metadata-only/legacy-unrecoverable/missing-root, activity; TS `container-format` action/validators.
- Acceptance: duplicate a container, rename title and file, move to another project; links still open after move/rename; delete → Trash tab shows it → Restore returns bytes; delete then create a colliding name → Restore uses suffix; legacy deleted row shows unavailable.

**E8 — Recent, pins, quick open.** Depends: E6, E7.
- Build: migration 0010; recent/pin commands and library listing; record open; Create Pinned/Recent groups and pin toggle; quick-open entries in palette (pins, recents, title); exclusions for trashed/deleted items.
- Tests: Rust upsert/count/order/prune/pin/hidden-trash/library tests; TS ordering/filtering helpers.
- Acceptance: open several containers → Recent order updates; pin one → top of Create and quick open; trash a pinned container → hidden from Create/quick open; restore → pin returns.

**E9 — Cross-container search with jump to location.** Depends: E1, E7.
- Build: migration 0011; `container_search.rs` refresh/query commands; Create search UI with project scope and skipped notice; `editor-search-location.ts`; container tab `pendingLocation` focus in all four editors; result navigation.
- Tests: Rust index refresh on create/save/external edit/rename/move/trash/restore, skip binary/oversize/missing, FTS quoting, limits, location data; TS location tests for Markdown line, outline line, CSV cell incl. quoted newlines, canvas node/edge.
- Acceptance: create matching text in all four kinds; search from Create → results grouped with snippets; clicking each opens the tab at the right line/cell/node/edge; edit a file externally, search again → snippet updates; missing/binary/oversized skipped notice.

**E10 — Project references in files.** Depends: E1, E6.
- Build: migration 0012; Rust `editor_refs.rs` parse/validate/sync in save + tests; TS `editor-references.ts` picker and rendering; `ngw://` click handling via workspace; milestone artifact surface; preview/stage/grid/canvas label resolution; Create links/Inspector backlinks show synced rows.
- Tests: Rust parse/escape/validation/sync/origin preservation/deleted-target tests; TS parse/serialize/label escaping/click mapping/missing-target tests; export escaping case.
- Acceptance: insert task, milestone, container, and project references into all four kinds; labels click-jump to the right artifact; delete a target → label shows Missing item and text stays; manual links remain after save; backlinks show in Inspector/Create.

**E11 — Document workbench pass.** Depends: E1, E2, E6, E10 (reference rendering).
- Build: text snapshot history + shortcuts; interactive task checkboxes; table helper panel; outline rename; table-aware stats; shared FindBar; Focus/Read-only integration; text drop; paste normalization/2 MiB guard; spell-check check; pure model additions.
- Tests: `editor-history` text snapshots; `markdown-model` table ops (escape/pad/align/delete limits), task toggle line targeting, heading rename, stats; `editor-input` CRLF/large paste; find bar behavior helpers.
- Acceptance: toggle a task in Preview and see source change to `[x]`; edit a table cell, add/remove row and column, source stays valid Markdown; rename a heading from Outline; undo/redo typing and toolbar edits; paste CRLF text → LF, oversized paste refused with overage; Task helper hidden on unsupported tables.

**E12 — Slides workbench pass.** Depends: E1, E2, E6, E11 (shared paste/find helpers).
- Build: structured undo/redo; pointer drag reorder with drop indicator + keyboard alternative; Grid view; per-slide word count/limit warning; find/replace; Focus/Read-only; text drop; windowed filmstrip/grid; extract `SlidesGrid`/`SlidesPresenter`; presenter check.
- Tests: `slides-model` move-to-index, drag/drop ordering pure helper, word count/limit, find/replace across title/bullets/deck title, CRLF paste; serializer round-trips.
- Acceptance: drag a slide and reorder; `Alt+Arrow` does the same; open Grid view, select/enter slide; set limit below a slide count → visible warning, no save block; find/replace title/bullet; undo/redo; Present still navigates and exits Esc; read-only allows Present but not edits.

**F1 — Speaker notes (format approved 2026-12-30).** Depends: E12.
- Build: outline parser/serializer for `::: notes` with line errors; notes editor in inspector; notes indicator/grid marker; Presenter notes pane; export integration hooks; tests for old-file invariance and malformed blocks.
- Tests: `slides-model` notes round-trip after bullets and after bulletless header, notes on `# Deck` or before next slide placement refused, duplicate/misplaced/nested blocks refused with line number, `:::` exact line closes block and indented `:::` stays text, CRLF, empty notes removal, old-format strictness; HTML export later; presenter/helper tests.
- Acceptance: add notes to two slides, save/reopen; notes remain; present shows notes only in presenter pane; file contains documented blocks; open an old deck → unchanged; malformed block shows line error and Save disabled.

**E13 — Spreadsheet formulas, fill, structural edits.** Depends: E1, E2.
- Build: `$` absolute/relative refs in parser/evaluator; pure reference rewriter; Fill down; insert above/below/left/right; delete row/col with confirm; rewrite all formulas (`#REF!` on deleted targets); totals-row action; undo/redo for all; grid edit flow for rewritten formulas.
- Tests: `formula-model` `$` parse/eval, rewrite on insert/delete/fill/sort mapping, mixed anchors, ranges, `#REF!`, cycles, strings with `$`; `csv-model` fill down values/formulas, insert at index; tests that raw CSV keeps formulas.
- Acceptance: `=SUM($A$1:A2)` fill down keeps `$A$1` and shifts `A2`; insert row above → refs shift; delete referenced row → `#REF!` visible, undo restores; insert left/right/above/below via choices; Add totals row adds SUM formulas; CSV saved with formula text.

**E14 — Spreadsheet grid operations.** Depends: E2, E6, E11, E13.
- Build: sort A→Z/Z→A with formula remap + confirm + undo; view-only filter with clear; frozen header view; row/column stats in status bar; find/replace raw cells; remove duplicate rows; number display setting in grid/stats/export model; TSV CRLF/large-paste message and paste-into-range fill; tests.
- Tests: `csv-model` sort stable/mapping/filter/dedupe/stats/find/number formatting/TSV fill; formula remap tests after sort; view state never serializes; `editor-find` spreadsheet cell locations.
- Acceptance: sort a small table with a SUM row and confirm values stay correct; filter column → row count/filter bar, CSV unchanged, reload clears filter; freeze header and scroll; select row/col → stats; find/replace raw cell; dedupe removes later duplicates with undo; set 2 decimals → grid changes, formula bar/CSV unchanged; paste CRLF TSV fills range; >50,000 cells refused with message.

**E15 — Canvas workspace pass.** Depends: E1, E2, E6, E11 (paste helpers).
- Build: marquee select, Shift/Cmd-click, group drag preview/commit, keyboard group move/delete/duplicate; align/distribute/auto-layout; alignment guides; node/edge search+replace; app-local lock; focusable nodes/link list a11y; minimap/viewport culling; extract `CanvasNode`/`CanvasInspector`; text drop; undo/redo coverage.
- Tests: `canvas-model` marquee intersection, group move/duplicate with internal links, align/distribute/grid layout, guides, lock filtering, search/replace, bounds/culling, reverse links, snapping; `editor-find` canvas locations; lock storage tests (TS).
- Acceptance: drag a marquee around multiple nodes and move by keyboard; align/distribute/auto-layout with undo; drag near another node → guide appears, release aligns; lock a node → cannot move/edit/delete, unlock works, `.canvas` has no lock field; search node/edge, Enter centres match; Tab reaches nodes with screen-reader names; minimap click pans.

**F2 — Canvas styles (format approved 2026-12-30).** Depends: E15.
- Build: strict optional-field parser with line/column errors; shape/colour/link-style setters; omit-default serializer; stage classes/SVG styling; inspector controls; read-only respect; round-trip tests.
- Tests: `canvas-model` optional validation, defaults, omit-default round-trip, old files unchanged, style preservation through edits/undo; SVG mapping tests; errors for bad values/types/unknown fields.
- Acceptance: style a node and link; JSON gains only documented optional fields; reload looks the same; reset to default removes fields; old canvas saves without added fields; bad field value refused with line/column; SVG export later reflects styles.

**E16 — Document and Slides exports + print.** Depends: E11, E12, E10, F1 if approved.
- Build: `markdown-html.ts`, `slides-html.ts`; backend `export_rendered_container` + command; shared Export panel; document print CSS + Slides print CSS; Print action with WebView support check and HTML-export fallback notice; activity `exported`.
- Tests: TS HTML escaping/no script/no remote refs, links/`ngw://` labels, tables/tasks, empty doc, deck sections/counter/key script/print CSS/notes if F1; Rust export format-kind validation/collision/no-overwrite/8 MiB/activity tests.
- Acceptance: export a document and a 3-slide deck to a folder; open both in a browser offline → rendering correct, deck arrows/Space/Home/End/Esc work, print preview shows all slides; export again creates ` 2` suffix; Print opens system print dialog or shows the fallback notice; source files unchanged.

**E17 — Spreadsheet HTML and Canvas SVG exports.** Depends: E14, E15, E10, F2 if approved.
- Build: `spreadsheet-html.ts` (all rows or current filtered/sorted view choice, displayed number format), `canvas-svg.ts` (nodes/shapes/styles/links/arrows/labels); export panel options; activity `exported`; backend kind-format checks.
- Tests: TS sheet HTML values/alignment/error cells/filter choice/number display; canvas SVG bounds/escaping/shapes/dash/system colours/no scripts/empty canvas/5,000-node refusal; Rust export tests.
- Acceptance: export filtered + sorted sheet HTML → caption states view, values formatted, open offline; export canvas SVG → open in browser/Preview, arrows/labels/styles correct; second export suffixed; source CSV/canvas unchanged.

**E18 — File drops into Create.** Depends: E7, E11–E15 parsers.
- Build: Tauri drop listener, `inspect_dropped_file` + `create_container_from_text` commands, preview/confirm dialog with kind guess + pure parser validation, refusal messages, activity; text drops wired in editors.
- Tests: Rust path/limit/UTF-8/name/collision tests, no write on failed validation; TS kind guess/validation/preview helpers; oversized/binary refusals.
- Acceptance: drag a valid `.md`, `.csv`, `.canvas` (and an outline `.md`) from Finder onto Create → preview shows kind/size/valid; Confirm creates file with exact content; invalid format, binary, or >2 MiB shows refusal and creates nothing; drop text into an editor field inserts normalized text.

**E19 — Large-file performance, accessibility, and docs.** Depends: all prior accepted slices.
- Build: viewport windowing/culling/deferred updates for all four editors + benches; a11y fixes (grid labels/live region, focusable canvas nodes, labels, dialog focus, status/alert roles, reduced motion); fixture commands and measurements in `docs/EDITOR-USAGE.md`; final `progress.md` entries with numbers; fix any missed gaps.
- Tests: pure benches (`*.bench.ts`) for parse/eval/diff/svg; regression tests for windowing helpers/culling/viewport math; full suites and build; a11y manual checklist; `tauri:dev` fixture checks.
- Acceptance: use the documented fixture commands to create 1 MiB Markdown, 200-slide deck, 2 MiB CSV (20,000 rows), and 500-node/1,500-edge canvas; open each without freezing; type/scroll/pan and check targets; Tab through toolbar, grid, canvas nodes, dialogs; verify screen-reader labels and visible focus; empty states on fresh containers. Record any missed target as a risk with a Worker follow-up.

**Definition of done for every slice:** pure tests first for model logic; Rust tests for backend behavior; `cargo test`, `cargo check --all-targets`, `npx vitest run`, `npm run build`; real numbers logged in `progress.md`; `docs/EDITOR-USAGE.md` updated; no new dependencies; no studio-to-studio imports; no raw CSS colors; no commits/pushes. After E19 (or after the last accepted slice if F1/F2 are declined): one independent audit round, fix worthwhile findings, re-check, append a remediation checkpoint.

---

## 9. Test strategy and quality gates

- **Pure TS (Vitest, node env):** every model in §6.1 gets table-driven tests for normal paths, boundaries, refusals with line numbers, round-trips, undo/redo, and "view state never serializes" invariants. Existing 255 tests stay green; no DOM test dependency is added. Component behavior is verified through pure state helpers and `tauri:dev` acceptance.
- **Rust:** every new command/service/repository/migration has DB+disk tests in `tests/` using temp project folders and in-memory/file SQLCipher fixtures (existing pattern). Required coverage: migration safety copies, no overwrite, conflict mtime+size, missing file, backup failure aborts, snapshot/commit failure keeps draft, caps/prune, move/trash copy verification, search refresh/invalidations, reference sync origin isolation, export/import validation/limits, activity actor/time, path traversal/name validation.
- **Benchmarks:** `*.bench.ts` run with `npx vitest bench` on this machine; numbers recorded, not asserted as correctness. Fixtures and manual steps in `docs/EDITOR-USAGE.md`.
- **Behavior not verifiable headless (owner checks in `tauri:dev`):** rendered layout and focus order across all dialogs/panels, native window-close guard, native drag/drop from Finder, WebView spell check, system print dialog/print CSS, clipboard permissions, screen-reader announcements, actual perceived latency on target hardware. These are listed in each slice acceptance and the final report will say they were not viewed.
- **Checks per slice:** `cargo test` (in `NgWorkbench/src-tauri`), `cargo check --all-targets`, `npx vitest run`, `npm run build` (in `NgWorkbench`). No broad audits or commits. One audit round after the last slice.

---

## 10. Risks

| Risk | Impact | Mitigation / verification |
|---|---|---|
| External process edits between final stat and rename | Rare silent overwrite despite mtime/size check | Immediate pre-rename re-stat narrows the window; document residual race; backup before overwrite always exists; owner test with external editor. |
| mtime+size still collides (same size, same timestamp) | Missed external change | Size adds a second signal; timestamp resolution on macOS is sub-second; content hash would need a new dependency; accepted residual risk documented. |
| File write and DB/snapshot mismatch on crash | File newer than DB or missing history row | Draft remains until DB+snapshot success; next open compares disk/base; snapshot temp+rename; tests simulate commit/write failures. |
| Multi-window edits/drafts | Draft overwrite or confusion | Drafts keyed by `(container, window)`; close/open lists all drafts; second window Save yields a conflict; per-window draft tests; no cross-window draft overwrite. |
| Drafts/history/backups/Trash plaintext under app data | Sensitive content outside project root | Same user account and exposure class as project files; cache DB stays encrypted; docs state location; no cloud sync; caps limit volume. |
| Spreadsheet formula rewriting bugs | Wrong values or `#REF!` after fill/sort/insert/delete | Pure rewriter with exhaustive tests (`$` anchors, ranges, strings, cycles, mapping after sort); undo; confirmation for sort/delete; never change raw formulas on load. |
| Large files freeze UI / full-grid evaluation | Poor responsiveness up to 2 MiB | Deferred parsing, DOM windowing, culling, bounded diff, benches + fixtures; Worker fallback if target missed; measured before/after in `progress.md`. |
| F1/F2 break older builds for new files | New files not editable in older version | Additive optional syntax/fields; old builds refuse with line/column and never rewrite; old files unchanged; explicit owner format approval; tests for old-file and strict-parser behavior. |
| Native capabilities differ in WKWebView (print, drop, spell check, clipboard) | Feature does not work as expected on macOS 13 | Feature-detect, clear notice, HTML export fallback; owner acceptance in `tauri:dev`; report unverified behavior honestly. |
| Search index stale or slow | Wrong/missing hits or UI wait | Refresh stale entries by mtime/size on each search; FTS query limited to 100 hits; saves/moves/trash invalidate meta; skipped-file count; tests cover invalidation. |
| Trash restore collision/missing bytes/root | Restore lost or overwritten | App-managed Trash + `.trash.json`; collision-free restore; refuse when project root missing; metadata-only restore shows missing-file state; legacy rows marked unrecoverable. |
| App-data retention growth | Disk use over time | Per-container caps + 512 MiB global quota; oldest-first prune only after success; never prune drafts/newest version; notices on prune failure. |
| UI consistency drift while splitting large components | Different save/error behavior per editor | Shared `EditorFrame`, dialog, conflict/recovery/history panels, status bar; E1 establishes contract; per-slice acceptance uses the same Save/Discard/Reload/Back checks. |
| Headless session misses visual/a11y regressions | Broken layout/focus unseen | Pure helpers + explicit `tauri:dev` acceptance per slice; final report lists what was not viewed; one final audit; owner visual QA. |

---

## 11. Open questions for the owner

| # | Question | Recommended choice |
|---|---|---|
| Q1 | Approve format extension **F1** for slide speaker notes (`::: notes` … `:::` blocks in the outline)? | **Approve.** One file, additive, old decks unchanged; old builds refuse new files with a line number instead of losing content. If declined, S4/F1 is dropped. |
| Q2 | Approve format extension **F2** for optional canvas node/link styles (`shape`, `color`, link `style`, `color`)? | **Approve.** Additive optional fields, old files round-trip without fields, SVG export reflects styles; old builds refuse new files safely. If declined, N6/F2 is dropped. |
| Q3 | Container Trash destination: app-managed Trash under app data, or keep system `~/.Trash` with recorded paths? | **App-managed Trash.** Restore is reliable and never overwrites; files remain plain under app data and are not purged by the app. System Trash may be emptied and loses the path. |
| Q4 | Retention caps as listed in §6.4 (50 versions / 32 MiB per container; 10 backups / 20 MiB; drafts kept until saved/discarded; 500 activity rows; 50 recent rows; 512 MiB global quota)? | **Use these defaults.** They bound growth and never drop active drafts or the newest version; all are constants easy to change during E3–E5. |
| Q5 | Direct PDF/PNG file generation vs print-to-PDF and HTML/SVG only? | **Keep out of scope.** Print uses the system dialog (Save as PDF) and exports are HTML/SVG; PNG/PDF generation would need a new dependency or brittle rasterization. Revisit as a separate approved scope if needed. |
| Q6 | Rename and move semantics: rename may also rename the file in the same folder with a suffix on collision; move is between projects only (no custom folder tree)? | **Approve.** Avoids a folder manager and overwrites; container ids and links stay stable; source mtime is preserved where possible. |
| Q7 | Object lock: app-local lock now (does not travel with file), or portable lock added to the canvas format? | **App-local now.** Keeps F2 limited to visual styles; a portable `locked` field can be added later as another explicit format decision. |
| Q8 | Activity log identity: only "NgWorkbench" vs "Outside the app", with detection time for external changes, no OS username/process lookup? | **Approve.** This is all the local app can know without new OS/account integration; avoids false attribution. |
| Q9 | Settings scope: per editor kind and machine (e.g. all Spreadsheets share font size/number display), not per container? | **Approve per-kind.** Matches "per-editor settings", keeps files format-clean, and avoids hidden per-container config; per-container overrides can be added later if needed. |

Owner decisions (2026-12-30): the plan is approved; Q1 (F1 slide speaker notes) and Q2 (F2 canvas styles) are approved; Q3–Q9 apply as recommended. Implementation starts with slice E1. Any further format change still needs explicit owner approval.

