# Build studio usage guide

Status: **complete (BLD-1–BLD-9 + own code surface BN-1–BN-10, 2026-12-31)** —
repositories, read-only Git status, coordinated VS Code handoff, own code
surface (X1–X10, full editor extras, Stage E AI chat), async dev commands with
diagnostics, commit links, issues, releases, snippets & environment.
Plans: `docs/build-studio-plan.md`, `docs/build-studio-nextgen-plan.md`.
Checkpoints: `docs/build-studio-progress.md`.

## Repositories

1. Select a project in the sidebar, then open the **Build** studio
   (`Cmd+4` also works).
2. Paste the absolute path of a local Git folder (for example
   `/Users/you/my-repo`) and press **Link repository**. The display name
   defaults to the folder name.
3. Linking only records the path in NgWorkbench. The folder is not moved,
   copied, or modified, and **Unlink** removes only the link — repository
   files are never touched.

A path that does not exist, is not a folder, or has no `.git` is refused with
a message. Linking the same folder twice to one project is refused as a
duplicate.

## Git status panel

Selecting a repository shows, read live from `git` (no network, no writes):

- the current branch (or detached HEAD), upstream, and ahead/behind counts;
- changed files grouped by kind — Staged, Unstaged, Staged + unstaged,
  Untracked, Conflicted — with counts;
- the 20 most recent commits (short hash, subject, author, date).

**Refresh** re-reads the repository. If the folder moved or `git` is not on
PATH, the panel shows the exact problem instead of empty data.

## Open in VS Code

The header shows whether the VS Code CLI (`code`) was found and where. When
it is found:

- **Open in VS Code** on a repository opens that folder in a coordinated
  VS Code window.
- **Open in VS Code** on a changed file opens just that file.

After launching, a notice names the project (and task, when launched from a
task context) so you can return to the right place here. VS Code is a
separate companion window — nothing is embedded, and no extension is
required. When `code` is not found the buttons are disabled and the header
explains how to enable them; Git status keeps working regardless.

## Code (own editor surface)

In the **Code** tab, pick a linked repository and browse its files
(build/dependency folders such as `node_modules` and `target` are hidden;
very large repos are capped with a notice). Opening a file creates a
**build_file workspace tab** — it behaves like other artifact tabs
(reopen focuses it, Cmd+W closes it, sessions restore it while the file
still exists).

- **File tree actions (BI-1)**: use **+ New file** and **+ New folder**
  (or the inline `+File` / `+Dir` / `Rename` / `Trash` controls on any
  tree row) to create, rename/move, or trash files and folders inside the
  linked repository. `.git` and paths outside the repo root are refused,
  duplicates never overwrite, and **Trash** uses a two-step confirm and
  moves files to `~/.Trash` (never permanently erased).
- **Repo-wide Search & Replace (BI-1)**: press **Search & replace** to
  run a dry-run preview across the repository (optional comma-separated
  path filter such as `*.rs, src/`, whole-word, and match-case toggles),
  select which files to update, and apply atomically with `mtime`/size
  conflict checks (externally edited files are skipped and reported).
- **Live filesystem watching (BI-2)**: linked repositories open in the
  Code tab, Git status panel, or editor tabs are watched automatically
  with 200 ms debouncing (ignoring heavy build folders and `.git/objects`).
  Clean open buffers reload transparently when a file changes on disk;
  unsaved buffers show a notice instead of overwriting your edits.

In the tab you can edit the file with:

- **Save** (`Cmd/Ctrl+S`), **Discard changes**, **Reload from disk** —
  closing or switching away with unsaved text asks Save/Discard/Cancel
  (the shared shell dialog). Saves are conflict-checked: if the file
  changed on disk since you opened it (mtime or size), nothing is
  overwritten and you reload first.
- **Go to line**, line/column status, UTF-8 byte count, **Wrap** toggle.
- **Open in VS Code** hands the same file:line to the coordinated VS Code
  window (nothing is embedded).

Files over 2 MiB or not valid UTF-8 are refused with a message, exactly
like the Create editors.

Editor extras (BN-3/BN-4, editor core swapped to CodeMirror 6 in BI-3):

- Syntax highlighting, bracket-pair highlighting, and occurrence
  highlighting for the word at the cursor (very large files switch
  highlighting off and say so in the status bar).
- **Font**/**Tab** selects and **Wrap** persist as editor settings;
  **Lock** makes the file read-only for this session.
- **Symbols** lists heuristic declarations (functions/classes/methods…)
  in the file — click to jump. The breadcrumb above the file shows the
  path and the symbol at the cursor line. This is a lightweight scan,
  not a language server.
- **Quick open** in the Code tab fuzzy-matches file paths; Enter opens
  the best match.
- **Insert snippet** inserts a stored snippet at the cursor (`$1`, `$2`,
  `${3:default}` tabstops — Tab cycles, typing exits); **Save selection
  as snippet** stores the selection with a `path:line` source reference.
  Clicking a snippet's source reference in the Snippets tab opens that
  file with a context chip.
- A context strip shows the repo branch and, when a file was opened from
  a snippet/task/etc. in the same window, where it was opened from.

- **Diff** toggles the working-tree diff for the open file (tick
  **Staged changes** for the index version). Added/modified/deleted and
  binary files are labelled; output is capped and says when truncated.
- **Split…** opens a second file in a side-by-side pane with its own
  Save/Discard. The split pane is session-only: closing a dirty split
  asks inline first, and only the primary tab is covered by the shared
  unsaved-changes dialog.

- **Find** (`Cmd/Ctrl+F`) opens find/replace: literal or regex, match-case
  toggle, prev/next, replace one/all, live match count, invalid-regex
  errors shown inline.
- **Multi-cursor**: `Cmd/Ctrl+D` adds the next occurrence of the word at
  the cursor (typing, Backspace/Delete, and Enter then apply at every
  cursor; Esc or arrow keys clear extras). **Alt+drag** makes a column
  (rectangular) selection across lines, best-effort via the webview's
  caret API. Extra cursors show in the status bar.
- **Auto-indent** on Enter copies the line indent (+1 level after
  `{`, `(`, `[`, `:`); **Tab** inserts the configured tab width.
  Auto-closing brackets/quotes can be toggled in editor settings
  (`auto_close`, persisted).
- **Format on save**: pick a stored dev command in the header select;
  after each successful save it runs and the formatted file is reloaded
  (a formatter failure never blocks or loses the save).

- **Blame** (BN-7): toggles a read-only `git blame` gutter aligned next
  to line numbers (short hash, author, date; hover for commit summary).
  Capped at the first 2,000 lines and automatically disabled on very large
  files.
- **Preview** (BN-7): shown for `.md`/`.markdown`, `.html`/`.htm`, and
  `.svg` files. Markdown uses a Build-owned minimal React renderer (no
  raw HTML); HTML and SVG render inside a locked `<iframe sandbox="">`
  with scripts, forms, popups, and same-origin access disabled. Files
  over 512 KiB show a size notice instead of rendering.
- **References** (BN-7): searches the word at the cursor (or any typed
  query, with Whole word and Match case toggles) across the linked
  repository's non-heavy text files (binary and >512 KiB files skipped,
  capped at 200 matches). Clicking a result jumps directly to `file:line`.
  This is a literal text scan, not an LSP.
- **Problems & diagnostics gutter** (BN-8): dev commands run
  asynchronously with live output polling and a **Cancel run** button
  (plus **Re-run…** and **Clear**). Output is heuristically parsed for
  `rustc`/cargo, `tsc`, `pytest`/Python tracebacks, and generic
  `path:line` messages (not an LSP). Open files in the same repository
  show gutter markers, squiggle underlines, and a **Problems** panel with
  one-click jump to `file:line` or **VS Code**.
- **AI Chat** (BN-9, Stage E controls): optional side panel in a
  `build_file` tab, **disabled by default**. Open **Settings** inside
  the AI panel to enable it, enter an OpenAI-compatible base URL (such as
  a local `http://127.0.0.1:11434/v1` server or a remote HTTPS provider;
  non-loopback HTTP is refused), set the model name, and save your API
  key. The API key is stored only in the macOS Keychain via the Rust
  backend — it is never written to the database, logs, or returned to
  the frontend (only a boolean `has_key` status is exposed; loopback
  providers allow an empty key, remote hosts require one). All requests
  are proxied through the Rust backend with a 120 s timeout and 1 MiB
  response cap.
  - **Explicit data boundary**: nothing from the file or repository is
    sent automatically. Use the context buttons (**+ Selection**,
    **+ File**, **+ Diagnostics**) to attach chips; each chip shows its
    label and character count and can be removed before sending.
  - **Quick actions & safe apply**: **Explain**, **Fix diagnostics**, and
    **Rewrite** prefill prompts with explicit attachments. When a reply
    contains fenced code blocks, pressing **Preview apply** shows the
    code side-by-side with the target (selection or cursor) before
    **Apply as unsaved edit** inserts it into the editor buffer. AI never
    auto-saves to disk.
  - **Sessions & audit log**: chat sessions and messages are stored as
    normal encrypted workspace records and can be deleted per session.
    The **Audit** view lists every outbound send with metadata only
    (destination host, model, attachment labels and character counts,
    prompt/response character counts, timestamp) — never the API key or
    raw prompt/file text.

## Dev commands

In the **Dev Commands** tab you can store named commands per repository
(for example `cargo test --lib`) with an optional working folder inside the
repo and a timeout (default 120 s, 1–600 s).

- As you type, the exact argument list the command will run as is shown.
  Quoting works like a shell (`"hello world"`, `'single quotes'`), but there
  is **no shell**: `;`, `&&`, `|`, `>`, backticks, and `$(…)` are refused.
  Quote them (for example `echo "a;b"`) when they are literal data.
- **Run…** opens a consent panel showing the exact command, its working
  directory, and its timeout. Nothing runs until you press **Run command**.
- Runs execute asynchronously (polled every 250 ms while running) with a
  **Cancel run** button, **Re-run…** (re-opens consent), and **Clear**.
- Output is captured (with a size limit; truncation is reported), the exit
  code, cancellation, or timeout is shown, and every run — including one
  whose program cannot be found — is recorded in the command's **History**.
- Parsed diagnostics (rustc/cargo, `tsc`, pytest/Python tracebacks,
  generic `path:line`) appear below the output as clickable links that
  open the file at the exact line in NgWorkbench or VS Code, and populate
  the editor's **Problems** panel and diagnostics gutter.

Commands always run inside the linked repository folder (or the chosen
subfolder). Deleting a stored command does not delete anything on disk.

## Commit links

In the **Commit Links** tab, pick a linked repository to see its recent
commits and existing links to this project's tasks.

- **Suggest links**: choose a matching rule, then press **Find suggestions**.
  Rules are explicit and chosen by you: *Task id in commit subject* matches
  a commit that contains the full task id or `#<last 8 chars of the task
  id>` (for example `#9f31ab02` — the last 8 are used because ids start
  with a timestamp nearby tasks share); *Task title in commit subject* matches on
  the task title text; *Manual links only* suggests nothing. Suggestions
  never create links — press **Link** on a suggestion to confirm it.
  Already-linked pairs are not suggested again.
- **Link manually**: choose a recent commit and a task, then link them.
  Linking the same commit to the same task twice is refused as a duplicate;
  a task from another project cannot be linked.
- **Linked commits** lists every link with the task name as a button that
  opens the task, the rule that matched it, and an **Unlink** action
  (two-step confirm; unlinks only the NgWorkbench record, never the repo).

## Issues

In the **Issues** tab, record a bug or problem with a title, reproduction
steps/details, a severity (Low–Critical), and the environment (OS, app or
tool versions — whatever you observed). A repository and/or a task from this
project can be linked; they must belong to the same project.

- The status filter row (**All / Open / In progress / Resolved / Closed**)
  narrows the list.
- Change an issue's status with its **Status** dropdown — any transition is
  allowed and recorded immediately.
- A linked task shows an **Open task** button; if the task has since been
  deleted, the row says so instead of linking nowhere.
- **Delete** is a two-step confirm and only removes the NgWorkbench record.

## Releases

In the **Releases** tab, track a version with its changes and known issues,
then work through its release checks:

- **Status** buttons move a release between Planned, Released, and
  Archived. Marking it Released stamps the release date; archiving keeps
  that date; moving back to Planned clears it.
- **Release checks** are tick-off items you add yourself (up to 50).
  Ticking a box or adding a check saves immediately — there is no separate
  save step — and the summary always shows how many are done.
- A repository can be linked to a release for context; it must belong to
  the same project.
- **Delete release** is a two-step confirm and removes only the record.

## Snippets and environment notes

In the **Snippets & Environment** tab:

- **Snippets**: store a title, language, code, an optional source reference
  (such as `src/retry.rs:10`), and an optional repository. The
  **Filter snippets** box matches title, language, code, and source
  reference as you type.
- **Environment notes**: record repeatable local setup (title + steps),
  optionally scoped to a repository — for example copying `.env.example`,
  installing dependencies, or the port the dev server expects.

Both kinds delete with a two-step confirm (record only; nothing on disk is
touched). Snippet code is capped at 32,768 characters; empty code is refused.
