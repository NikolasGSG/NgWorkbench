# Editor usage guide

Status: **E6 baseline (2026-12-31)** — container tabs, the shared editor frame,
per-editor settings, per-window drafts with autosave and recovery, safe saves with backups,
snapshots, and a conflict view, version history with diff and restore, the Activity panel,
command palette editor commands, the complete shortcut sheet, Read-only, and shell Focus
mode. This guide is updated at each slice of `docs/editors-upgrade-plan.md`.

## Open an editor

1. Open a project and go to the **Create** studio.
2. In the **Containers** tab, press **Edit** on a document, deck, spreadsheet, or canvas.
3. The container opens in its own workspace tab. One tab exists per container; pressing
   **Edit** again focuses the same tab.
4. **Open** still hands the file to the system default app. The formats on disk are unchanged:
   Markdown for documents, the Markdown slide outline for decks, CSV for spreadsheets, and
   `{ "nodes": [], "edges": [] }` JSON for canvases.

If the file is missing on disk, the tab opens and shows the problem with a **Try again**
button and a hint to use **Open** from the containers list.

## Shared editor frame

Every container tab uses the same frame, in this order:

- **Header**: title, kind chip, editor name, saved state (`All changes saved`, a red
  `● Unsaved changes`, or `Read-only`), and the relative path.
- **Controls row 1**: **Back** (closes the tab), **History**, **Activity**, **Pin** / **Unpin**
  (container tabs only), **Read-only**, **Focus** / **Exit focus**, **Settings**, **Shortcuts**.
- **Controls row 2**: **Save**, **Discard changes**, **Reload from disk**.
- **Message region**: errors (`role="alert"`), the Read-only notice, and notices
  (`role="status"`) in one fixed place below the controls.
- **Editor body**: the kind editor, with its own toolbar inside the frame.
- **Status bar**: position and context on the left, byte size and saved state/time on the right.

Buttons that cannot act are disabled. For example, **Save** and **Discard changes** are disabled
when there are no unsaved changes, during a save, or while Read-only is on.

## Tabs and unsaved changes

The editor registers a dirty guard with the workspace while a file is open. The guard asks
before any action that would unload unsaved text:

- closing the tab (× on the tab, **Back**, or `Cmd/Ctrl+W`),
- switching to another tab,
- switching to another studio,
- opening another artifact.

The shared dialog has three choices:

- **Save**: saves first and runs the action only if the save succeeds. A failed save keeps
  the dialog open with the error and leaves the text in the editor.
- **Discard**: drops the unsaved changes, then runs the action.
- **Cancel**: closes the dialog and keeps the tab and its text open.

**Reload from disk** and **Discard changes** also ask for confirmation while the tab has
unsaved changes. A save conflict or other write error does not remove the text; **Reload from
disk** reloads the file as it is on disk and discards the text. The browser `beforeunload`
warning also stays active while the tab is dirty.

## Safe save and conflicts

**Save** sends both the modification time and the size of the file version you opened. The
save runs in this order:

1. Check the file on disk. If it is missing, unreadable, larger than 2 MiB, or its time or
   size changed, the save stops with a conflict and writes nothing. A conflicting save makes
   no backup and no snapshot.
2. Copy the exact bytes of the file being replaced to
   `editor/backups/<container-id>/<timeMs>-r<revision>.bak` in the app data folder. If this
   copy fails, the save stops and the file, draft, and editor text stay as they were.
3. Write the new version to a temporary snapshot file. If this fails, the save stops before
   the project file changes.
4. Write the new text to a hidden temporary file, check the target one more time, and rename
   it over the file. If this fails, the project file, draft, and database stay unchanged.
5. Rename the snapshot to
   `editor/history/<container-id>/<savedAtMs>-r<revision>-<source>.snapshot` (source `save`),
   then commit the revision bump and the `saved` / `backup_created` activity rows in one
   database step.
6. Clear this window's draft and prune old history and backups to the caps (50 versions /
   32 MiB per container, 10 backups / 20 MiB per container, 512 MiB in total). Drafts are
   never pruned. If pruning cannot meet a cap, the save still succeeds and a notice reports it.

If the snapshot or database step fails after the file was replaced, the file has the new
text, the backup holds the old bytes, and the draft stays. The unfinished snapshot is never
listed, is removed the next time the file is opened or saved, and never counts toward the
storage caps. If the file changes again between the last check and the rename, the save
returns a conflict and removes the backup it just made for that attempt.

### Conflict view

When **Save** meets a changed, missing, unreadable, or oversized file, the shared conflict
view opens. It shows two read-only panes that you can reach with **Tab**: **Your version
(unsaved)** and **File on disk** (or the reason it cannot be shown). A line shows the base
file time and size and the disk file time and size.

| Action | When it is offered | What it does |
| --- | --- | --- |
| **Keep editing** | Always | Closes the view; your text and draft stay. Save will ask again. |
| **Reload from disk…** | The file on disk is readable text | Asks first, then discards your text and this window's draft and loads the file as it is now. |
| **Save mine as copy** | Always | Creates a new container `<title> copy` in the same folder (never overwrites), writes your text there, adds its first snapshot and activity, clears this window's draft, and opens the copy tab. The original file is unchanged. |
| **Overwrite file…** | The file on disk is readable text | Asks first, then re-checks the disk time and size from this view, backs up the current bytes, writes your text, adds a snapshot, and clears the draft. If the file changed again, a fresh conflict view opens. |
| **Recreate file…** | The file is missing | Asks first, then writes your text only if the file is still missing, adds a snapshot, and clears the draft. |

Reload, Overwrite, and Recreate are two-step actions: the first press shows the confirmation
and **Cancel** returns to the choice list. Unreadable or oversized files on disk are never
overwritten and never backed up. **Discard changes**, **Reload from disk** (toolbar), and a
confirmed **Discard** clear only this window's draft.

A conflict can also come from **Restoring a version** (see Version history). In that case the
same view opens with the version you chose as the local side (`Version to restore`) and the
current file on disk on the other side. **Overwrite file…** and **Recreate file…** then write
the restored version through the safe save path (backup first, new version snapshot, draft
cleared); **Save version as copy** creates a new container from that version and leaves this
window's text, draft, and the original file untouched. Nothing is written until you choose an
action, and a second outside change opens a fresh conflict.

### Activity rows

Safe saves record activity in the app database:

- `saved` (actor `NgWorkbench`) for a normal save, overwrite, recreate, or save-as-copy, with
the new size and time.
- `restored_version` when you restore a saved version, with the restored version id.
- `backup_created` when a backup was written before a save or restore.
- `duplicated`, `renamed`, `moved`, `trashed`, and `restored` for the Create container
  actions, with the paths involved; activity rows for a trashed container stay with it and
  remain visible after restore.
- `external_change`, `file_missing`, and `file_reappeared` (actor `Outside the app`) when an
  open, save, or disk-state check finds a disk state that differs from the last recorded one.
  The same disk state is recorded only once. The time is the time of detection, not the time
  of the outside edit.

Drafts remain the only place where typing is stored between saves. The conflict view and the
save never write partial content or change the documented file formats.

## Drafts and recovery

While you edit, the editor writes a per-window draft to the app data folder (never into the
project folder): `editor/drafts/<container-id>/<window-label>.json`. A draft is written 1.5 s
after you stop typing and at least every **Autosave interval** (5–300 s, default 15 s) while
you keep typing; that interval is counted from the first edit when no draft exists yet. The
draft is self-describing (container, project, kind, path, window, base file state, time,
text) and is replaced atomically. Each window has its own draft, so two windows editing the
same container do not overwrite each other.

- **Draft notice**: a successful draft write shows `Draft saved 14:06.` in the message region
  and the status bar shows `Unsaved changes · draft 14:06`.
- **Size limit**: text over 2 MiB (2,097,152 bytes) pauses autosave and shows a persistent alert
  with the byte overage. Your text stays in the editor and saving fails until you shorten it;
  nothing is truncated. The alert clears when the text fits again or is back to the saved text.
- **Open with a draft**: the editor reads the file on disk and lists the drafts for that
  container.
  - A draft whose text equals the file on disk is cleared automatically with no banner.
  - Otherwise a recovery banner shows each draft's source window (this window first, then
    other windows), time, size, and whether it is based on an older file version.
  - **Recover** loads the draft text as unsaved text and keeps the draft's original base file
    state, so a disk change since the draft was taken conflicts on Save instead of being
    overwritten. If the editor already has unsaved text, Recover asks first. The recovered
    text is saved as this window's draft until you save.
  - **Compare** opens the shared conflict view with the draft and the current file on disk
    (read fresh from disk), with Recover draft, Discard draft, and Close.
  - **Discard** removes that window's draft and clears it from the banner.
- **Missing or unreadable file**: the error state still lists drafts for the container with
  Recover, Compare, and Discard. Recover opens the draft as unsaved text in a recovered editor
  session; Compare shows that the file is missing on disk.
- **Own draft protection**: while a draft for this window is waiting in the banner, autosave
  does not overwrite it; Recover or Discard resumes autosave.
- **Save**, **Discard changes**, and confirmed **Reload from disk** clear only this window's
  draft. After **Save** there is no recovery banner on the next open.
- **Window close**: the Tauri close-requested guard flushes a draft first, then uses the shared
  Save / Discard / Cancel dialog (`before closing the window?`) when the editor is dirty. Save
  and Discard wait for this window's draft cleanup before the window closes. The browser
  `beforeunload` warning stays active and also requests a draft write.
- Draft lifecycle rows are recorded in the app database: `draft_discarded` when a draft file is
  removed and `draft_recovered` when you recover. They appear in the Activity panel.

## Version history

Every successful save and every restore keeps a snapshot of the saved text in the app data
folder (`editor/history/<container-id>/`); the project file formats are unchanged. Press
**History** in the editor frame to open the version list.

- **List**: saved versions appear newest first. Each entry shows the local date and time,
  the revision and source (`Saved`, `Restored`, or `Copied` for a new container's first
  version), and the text size. History keeps the newest 50 versions and 32 MiB per container;
  the oldest versions are removed after a save and the newest version is never removed. A
  notice shows when history is at the version cap or over the byte cap. History is never
  rewritten or trimmed in place.
- **Unreadable versions**: a snapshot file that cannot be read, is not valid UTF-8 text, or is
  larger than 2 MiB appears with an `Unreadable` warning and the reason. It cannot be selected
  for diff or restore.
- **Diff**: select a version to compare it with the current saved file. The diff shows line
  additions and removals, a summary of added, removed, and unchanged lines, and word-level
  changes inside changed lines (removed words struck through, added words in the accent
  color). Long unchanged runs are collapsed. Very large changes fall back to
  `Diff too large to show.` with both line counts. The diff compares with the saved file on
  disk; your unsaved editor text is not included, and a note says so while the tab is dirty.
- **Restore**: press **Restore this version…** and confirm. The restore runs through the same
  safe save path: it checks the file on disk against the time and size you opened, keeps an
  exact-byte backup of the bytes it replaces, writes the restored text, adds a new snapshot
  with source `Restored` (a new revision; old versions stay), logs a `restored_version`
  activity row, clears this window's draft, and prunes old history and backups. If the editor
  has unsaved text, the confirmation warns that the unsaved text and this window's draft are
  discarded; on success the restored text becomes the saved editor text.
- **Restore conflicts**: if the file changed on disk since it was opened, or is missing,
  unreadable, or too large, nothing is written. The shared conflict view opens with the
  version to restore as the local side (see Conflict view). **Overwrite file…** re-checks the
  disk time and size from the view, backs up the current bytes, and restores the version;
  **Recreate file…** is offered when the file is missing and writes the version only if it is
  still missing; **Save version as copy** creates a new container from the version. If the
  disk changes again before you confirm, a fresh conflict view opens.

## Activity panel

Press **Activity** in the editor frame to open the activity list for the current file. Rows
appear newest first and show the local date and time, the action, the actor (`NgWorkbench`
for actions in this app, `Outside the app` for detected disk changes), and a detail line.

- In-app rows: `Saved`, `Restored version`, `Backup created`, `Draft recovered`, and
  `Draft discarded` (later slices add created, renamed, moved, Trash, export, and reference
  rows).
- Outside rows: `Change detected outside the app`, `File missing`, and `File appeared` with
  the before and after size and time. The time is when the app detected the change, not when
  the outside edit happened. The app has no OS user identity.
- The internal disk-state marker that the app uses for detection is not shown in the detail
  text.
- The app keeps the newest 500 rows per container and removes the oldest rows. A notice
  shows when the list is at the cap. Activity rows for a trashed container stay with it and
  show again after a restore.
- **Refresh** reloads the list. **Close** or `Esc` closes the panel. A failed load shows the
  error with **Try again**.

## Editor settings

Press **Settings** in the editor frame (between **Focus** and **Shortcuts**) to open the shared
settings panel for the current editor. Changes apply at once and are saved in the app database
under the key `editor.settings.<kind>`. They never change project files.

| Editor | Settings and defaults |
| --- | --- |
| Document | Word wrap (on), font size 12–24 px (14), tab size 2/4/8 spaces (2), autosave interval 5–300 s (15), trim trailing spaces on save (off) |
| Slides | Theme, view only (Paper), word limit per slide 10–200 (40), autosave interval 5–300 s (15) |
| Spreadsheet | Font size 12–20 px (13), number display General / fixed 0–4 decimals / thousands separators / percent (General), freeze header row (off), autosave interval 5–300 s (15) |
| Canvas | Snap to grid by default (on), autosave interval 5–300 s (15) |

- **Document**: word wrap and font size change the Markdown source only; preview always wraps.
  **Tab** inserts the chosen number of spaces in the focused source, and **Esc** releases focus
  so the next `Tab` moves to the next control. Trim trailing spaces removes spaces and tabs at
  the end of each line when this document is saved; it is off by default.
- **Slides**: the theme is the same view-only theme picker as the top bar, and the chosen theme
  is remembered. The selected slide's word count (title and bullets) shows in the inspector
  and the status bar. A slide over the limit shows `Over limit by N words` without blocking
  edits or saving.
- **Spreadsheet**: font size changes the grid. Number display changes numeric cells and the
  selection stats only; the formula bar, raw copy, and the saved CSV keep their raw text.
  **General** keeps the existing display. Freeze header row keeps the first row visible while
  the grid scrolls. Both are view-only.
- **Canvas**: Snap to grid by default sets the starting state of the `Snap 16 px` toggle for
  each new canvas session; the toolbar toggle still changes the current session.
- **Autosave interval** controls draft autosave: drafts are written 1.5 s after you pause typing
  and at least every chosen number of seconds while you keep typing.
- **Reset to defaults** writes the documented defaults for the current editor.
- **Invalid stored settings**: if the stored value for an editor kind is not valid JSON or
  fails the type and range checks, the editor uses the defaults and shows a notice. Choose
  **Reset to defaults** (or save a valid setting) to replace the bad value. Invalid changes
  are refused and leave the stored value as it was.
- The settings panel is shared by all four editors, and its fields use only the app database;
  project file bytes stay unchanged.

## Status bar

| Editor | Position | Detail |
| --- | --- | --- |
| Document | `Ln 12, Col 4` | words and reading time, for example `201 words · 2 min read` |
| Slides | `Slide 3 of 12` | — |
| Spreadsheet | `B4` or `B4:D9` | rows × columns, for example `3 rows × 4 columns` |
| Canvas | `2 nodes selected · 14 nodes · 21 links` | zoom, for example `Zoom 100%` |

The right side always shows the UTF-8 byte size of the editor text and the saved state:
`Saving…`, `Unsaved changes`, `Unsaved changes · draft 14:06`, or `Saved 14:05` (local time).
A tab that is loading, missing, or unreadable shows `—` for unknown values.

## Read-only

Press **Read-only** in the controls row (or run **Turn Read-only on** from the palette) to
lock the open editor without changing its text. While Read-only is on:

- The header shows `Read-only`, and a notice says that edits, drafts, and Save are off.
- Editing tools are hidden and inputs are read-only in all four editors. Document keeps its
  view switch, preview, outline, and find navigation but hides the formatting toolbar and the
  Replace controls. Slides keeps theme, layout, and **Present** but hides add, move, duplicate,
  and remove. Spreadsheet keeps selection, navigation, and copy but hides editing, undo, and
  row/column buttons. Canvas keeps pan, zoom, fit, and selection but hides drag, the link
  handle, add, duplicate, delete, and link forms.
- **Save**, **Discard changes**, **Reload from disk**, and their palette commands are disabled.
  Draft autosave is paused; a draft that already exists and any unsaved text stay in place.
- History still lists and compares versions, but **Restore** is disabled with a hint.
- Closing a dirty tab or window still asks Save / Discard / Cancel. **Save** is refused with a
  message while Read-only is on; **Discard** or **Cancel** work as usual.

Press **Read-only** again (or run **Turn Read-only off**) to edit and save again. Unsaved text
is still there, and draft autosave resumes.

## Focus mode

**Focus** (or the palette command **Enter Focus mode**) is a shell-level mode: it hides the
sidebar, the tab strip, the inspector, and the editor header and toolbar, and gives the full
window to the editor body and status bar. **Exit focus**, `Esc`, the palette command **Exit
Focus mode**, or leaving the editor tab returns to the normal shell. `Esc` is ignored when a
presenter view, dialog, or other editor control has already handled it.

## Keyboard shortcuts

Press **Shortcuts**, run **Show keyboard shortcuts** from the palette, or press `?` (outside a
text field and when no dialog is open) to open the complete shortcut sheet. It lists the
shared keys plus the keys for the current editor.

Shared shortcuts:

- `Cmd/Ctrl+S` saves (it does not bypass an open guard dialog and is ignored in Read-only).
- `Cmd/Ctrl+K` opens or closes the command palette.
- `?` opens the shortcut sheet.
- `Esc` in Focus mode exits Focus mode.
- `Cmd/Ctrl+W` closes the active tab and asks before discarding.
- `Cmd/Ctrl+\` shows or hides the inspector.
- `Cmd/Ctrl+Shift+N` opens a new window.
- `Cmd/Ctrl+1…9` switches studio.

Current editor keys:

- **Document**: `Cmd/Ctrl+B / I / K / E` formatting, `Cmd/Ctrl+F` find and replace, `Enter` /
  `Shift+Enter` in the find box.
- **Slides**: presenter arrows, `Space`, `Home`, `End`, and `Esc` to exit presenter view.
- **Spreadsheet**: arrows and `Shift+arrows`, typing or `F2` to edit, `Tab` / `Shift+Tab`,
  `Esc` to cancel a cell edit, copy/paste, `Delete` / `Backspace`, undo/redo.
- **Canvas**: arrows and `Shift+arrows` to nudge, `Delete` / `Backspace`, `Cmd/Ctrl+D`
  duplicate, undo/redo, pan and zoom, `Esc` to deselect.

## Command palette

`Cmd/Ctrl+K` opens the command palette. Along with studios, projects, tasks, notes, sources,
and open tabs, it lists the active editor's commands. Type to filter by name or keys, use the
arrow keys, and press `Enter` to run:

- **Save changes** (`Cmd/Ctrl+S`) — enabled when there are unsaved changes, not during a save,
  and not in Read-only.
- **Find in file** (`Cmd/Ctrl+F`) — Document only (the other editors get find in later slices).
- **Enter Focus mode** / **Exit Focus mode**.
- **Turn Read-only on** / **Turn Read-only off**.
- **Show version history**, **Show activity**, **Open editor settings**, **Show keyboard
  shortcuts**.
- **Discard unsaved changes** and **Reload from disk** — hidden while Read-only is on.

Commands need an open file and are not listed while a dialog or conflict view is open. The
palette closes after a command runs.

## Duplicate, rename, move, Trash, and restore

The Create studio container rows have four actions next to Edit, Open, and Links:

- **Duplicate** copies the exact file bytes into a new container in the same project. The new
  title is `<title> copy` (capped at 120 characters) and the new file is a sibling path from
  that title (`documents/brief-copy.md`), with `-2`, `-3`, … added when the path is taken on
  disk or in the database. The file must be a regular file of at most 32 MiB (larger files are
  refused before any copy). The original file, links, and drafts are not copied. When the bytes
  are UTF-8 text of at most 2 MiB, the copy starts with a revision 0 history snapshot with
  source `duplicate`. Activity rows `duplicated` are logged on both the copy and the original.
- **Rename** opens a dialog. The title is always updated. With **Also rename the file to match
  the new title** checked, the file is renamed in the same folder to the new title slug with the
  same extension (`documents/brief.md` → `documents/plan.md`), and a numbered suffix (`-2`, …)
  is used when the name is taken; nothing is overwritten. The title slug rule is the same as
  for new containers. When the file is missing on disk, the file rename is refused (the title
  stays unchanged); a title-only rename still works. A database failure renames the file back.
  Activity row: `renamed`.
- **Move** opens a dialog with the other live projects of the workspace. The container gets the
  kind's default path in the target project (`documents/brief.md`), with a numbered suffix when
  that path is taken, and the file is copied with verification so the modification time is kept
  where the operating system permits. Then the row (project and path) and a `moved` activity row
  are saved in one transaction, and the old file is removed last. The old file is removed, not
  kept in the app Trash, because the container stays live in the other project. If the old file
  cannot be removed, both copies stay and a notice shows the leftover path. Links, history,
  snapshots, and drafts stay with the container id. Moving to the same project, to a project
  with a missing folder, or from a missing source file is refused and changes nothing.
- **Move to Trash** moves the file to the app-managed Trash under app data:
  `editor/trash/<container-id>/<file-name>` plus a `.trash.json` record (container, project,
  kind, title, original path, time, file name). The order is: verified byte copy and record
  first, then soft-delete the row and log `trashed` in one transaction, then remove the source
  file. A missing source file is an error and the container stays live. If the copy, the record,
  or the database step fails, the row and file stay live and nothing is left in the Trash. If
  only the last removal fails, the container is in the Trash, the Trash copy is safe, and a
  notice shows the leftover path. The filename in the Trash uses a `-2`, … suffix when a file
  with that name is already there.

The **Trash** tab of Create lists the deleted containers of the active project (newest first)
with title, kind, original file, status, and Trash time:

- **Restore** returns the container. The project folder and a Trash record are required; a
  missing project folder refuses the restore and keeps the Trash entry. The original path is
  used when it is free on disk and in the database, otherwise a numbered suffix is added
  (`documents/notes-2.md`). The Trash bytes are copied to the destination with verification
  (never overwriting), then the row is restored and `restored` is logged in one transaction,
  then the Trash entry is removed. If the database step fails, the restored file is removed
  again and the Trash entry stays; if only the Trash cleanup fails, the restore succeeds and a
  notice reports it. When the Trash bytes are missing, the record is restored without a file
  and the container shows `File missing`.
- Deletions made before this upgrade have no `.trash.json` record. They show as unavailable
  with a reason, and Restore is disabled. An invalid Trash record shows the same.
- Removing Trash files permanently is done in Finder under the app data folder; the app never
  purges the Trash.
- An editor tab that is open on a container keeps its text and draft (keyed by container id)
  when the container is duplicated, renamed, moved, or restored from Trash. After a rename or
  move, the container's current path is used on Save. After Move to Trash, the tab reports
  that the container was not found; Restore brings it back with the same id. Close or reload the
  tab if in doubt.

## Pinned, Recent, and quick open

Opening a container in its editor tab records the open in the app database (the cache DB,
tables `container_recent` and `container_pin`). Recording an open is not an activity event, so
it does not appear in the Activity panel. Each container has at most one recent row: opening
it again updates the time and increases the open count. The database keeps the newest 50
recent rows; older rows are removed when a new open is recorded.

- **Create groups**: the Containers tab shows a **Pinned** group and a **Recent** group above
the container table. Pinned lists every pinned container of the active project. Recent lists
the last 10 opened containers that are not pinned, newest first, with the opened time and the
open count. A container title in either group opens its editor tab.
- **Pin and unpin**: use **Pin** / **Unpin** on a container row in the Containers table, in the
  Pinned or Recent group, or in the editor toolbar. Pinning keeps the first pin time. The
  Pinned and Recent groups refresh after a pin change; the palette loads the new order the
  next time it opens.
- **Quick open**: the shell command palette (`Cmd/Ctrl+K`) lists the live containers of the
  active project, or of every live project when no project is active. The order is: pinned
  containers first (newest pin first, then title), then recently opened containers (newest open
  first), then the rest by title. The hint shows `Pinned`, `Recent`, or `Container`, plus the
  kind. Selecting an entry opens the container tab; the search matches the label and the hint.
- **Trashed and deleted items**: a container in the app Trash is hidden from the Create groups
  and from quick open, and a container of a deleted project is hidden too. A pin is not
  deleted when its container goes to the Trash: Restore brings the container back with its pin.
  Recent rows for a trashed container are kept but not shown.

## Search across containers

The Create studio **Containers** tab has a **Search containers** section. Type at least 2
characters and choose **Search** (or press Enter). The search reads the containers of the
active project; when no project is active, the section still shows on the Create page and
reads the containers of all live projects, with the project name on each result.

The app keeps an encrypted search index in the cache database (`container_search_fts` and
`container_search_meta`). Each search first refreshes the index for its scope: it stats each
live container file and re-reads it only when the size or modified time changed. Files that
are missing, unreadable, binary (not UTF-8 text or with NUL bytes), or larger than 2 MiB are
skipped; a notice reports how many files were skipped. Trashed containers and containers of
deleted projects are not searched. Saves, version restores, rename, move, Trash, and Restore
drop the index entry of that container so the next search reads the file again.

- **Results**: results are grouped per container, up to 100 containers, with up to 20 match
  positions each. Each result shows the container title, kind, project name, match count, and
  a snippet around the first match with the match text marked. A container with more than one
  match shows **Match 1**, **Match 2**, and so on.
- **Jump to the match**: choose a result or a match button to open the container tab at that
  place. The file is only read; nothing is saved or written, and the editor stays editable.
  Document selects and scrolls to the match line and column. Slides selects the slide that
  holds the match (the outline line shown for a slide is the start of that slide).
  Spreadsheet selects the cell (for example `B4`), including matches in quoted cells that span
  two lines. Canvas selects and centres the matching node, or highlights and centres the
  matching edge.
- **Split words**: when the query words occur separately in a file (for example `alpha beta`
  in `alpha ... beta`), the container still matches; its match count and snippet use the first
  word of the query, and the jump goes to that word.
- **Changed files**: the editor resolves the query again on the text it loads. When the match
  is gone (the file changed after the search), the tab opens at the top with a notice. When no
  container matches, the section shows `No results`.
- **Search rules**: the query is literal and case-insensitive; punctuation and FTS operators
  such as `AND`, quotes, or `*` are not treated as syntax. A query longer than 200 characters is
  refused with a message.

## Status and safety rules

- Formats on disk stay exactly as documented. Previews, themes, layouts, and views never
  write extra fields or lines.
- Files over 2 MiB or invalid UTF-8 are refused; nothing is written.
- Slides, spreadsheets, and canvases that cannot be rewritten without loss show a problem
  panel and never call the save path.
- A save checks both modification time and size. A changed, missing, unreadable, or oversized
  file returns a conflict and writes nothing (no backup, no snapshot). A missing file is never
  recreated by a normal save. A draft saved while the file was missing has no base time or
  size; if a file is on disk when you save it, Save shows a conflict (changed) instead of
  overwriting it, and Recreate is offered only when the file is missing.
- Backups hold the exact bytes that were replaced. Snapshots hold each saved version.
  History is never rewritten: a restore adds a new version and keeps the older ones until
  the caps remove the oldest.
- Activity rows are kept in the app database (newest 500 per container) and never store OS
  user identity or outside-edit times.
- Duplicate, rename, move, Trash, and restore never overwrite an existing file. Trash entries
  live under app data (`editor/trash/<container-id>/`) and are not deleted by the app.
- Recents and pins live only in the cache DB (`container_recent`, `container_pin`); they never
  change project files. Quick open omits trashed containers and deleted projects.
- The search index lives only in the cache DB (`container_search_meta`, `container_search_fts`).
  Search only reads project files and never writes them.
- Read-only and Focus mode are view states and are never written to project files or the
  database. Read-only keeps unsaved text in memory; it does not save, discard, or restore
  anything.
- If the file changed again before an overwrite or recreate is applied, a fresh conflict view
  opens and nothing is overwritten.
- Empty states cover loading, missing or unreadable files, zero slides, an empty sheet, and an
  empty canvas.

## Later slices

The remaining slices in `docs/editors-upgrade-plan.md` add references, editor workbench
passes, exports, accessibility work, and the approved format slices F1 (slide speaker notes)
and F2 (canvas styles). This guide will list each one when it lands.
