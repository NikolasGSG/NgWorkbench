# NgWorkbench

A local-first macOS workbench for planning projects, writing and organizing
documents, keeping a personal knowledge base, and tracking repositories —
all in one desktop app, with all data stored locally on your machine.

NgWorkbench is a **Tauri 2 + React 19 + TypeScript + Rust** application.
Content lives in files inside a user-chosen project folder; a single
SQLCipher-encrypted database (key held in the macOS Keychain) stores
structured records and metadata. There is no server, no sync, and no
account: the app works fully offline, and backups are manual encrypted
exports you control.

- **Platform:** macOS 13.0+ (developed and verified on Ventura 13.7.8, Intel x86_64)
- **Version:** 0.1.0 (pre-release, not yet bundled for distribution)
- **License:** none yet — all rights reserved

## Studios

The app is organized into six studios, switched from the sidebar
(`Cmd+1`–`Cmd+6`) or the command palette (`Cmd+K`). Studios never import
each other; the shell hosts them through a central registry.

| Studio | What it does | Status |
|---|---|---|
| **Plan** | Project/portfolio management: projects, phases, milestones, tasks (list + Kanban), dependencies and critical path, Today/backlog, saved views, recurring tasks, automation rules with preview and manual approval, time tracking with weekly planner and time reports, decision log, portfolio health, schedule-impact preview | Complete |
| **Create** | File-backed containers — documents, slides, spreadsheets, canvas — with a shared editor frame: tabs, unsaved-changes guards, safe saves with conflict review, drafts and crash recovery, version history, activity panel, editor settings, read-only and focus modes, full-text search across containers, templates, duplicate/rename/move/trash/restore | Complete |
| **Research** | Knowledge base: Markdown notes with tags and links/backlinks, a source library (details, excerpts, reading notes), knowledge graph, cross-note search, reference checks (broken links, missing sources), synthesis view | Complete |
| **Build** | Repository workspace: link local Git repositories to a project, Git status and commit history, commit-to-task links, an embedded CodeMirror 6 code surface (multiple languages, folding, multi-cursor, find/replace, snippets, references), dev commands, open-in-VS-Code, issue and release tracking, plus an optional off-by-default AI chat (see below) | Advanced; actively developed |
| **Operate** | Meetings, contacts, communication log, follow-ups, calendar/data/automation (planned) | In progress — data model and backend service layer landed; studio UI is the current development slice |
| **Deliver** | Review, package, export, and hand off finished work; reporting and closeout (planned) | Planned — placeholder |

See [`docs/EDITOR-USAGE.md`](docs/EDITOR-USAGE.md) and
[`docs/BUILD-USAGE.md`](docs/BUILD-USAGE.md) for the Create and Build guides.

### Build studio AI chat (optional, off by default)

Build includes an AI chat panel that is **disabled until you configure it**:

- You supply your own OpenAI-compatible endpoint URL and model name.
- The API key is stored only in the macOS Keychain — never in the database,
  logs, or the frontend.
- Requests are proxied through the Rust backend (120 s timeout, 1 MiB
  response cap) with only the context you explicitly attach.
- Sessions, messages, and a metadata-only audit trail are stored locally
  (migration `0013_build_ai_chat.sql`).

## Shell and workspace

- **Multi-window:** open as many full-workspace windows as you like
  (`Cmd+Shift+N`); each window keeps its own project/studio/tabs, data is
  shared, and every change broadcasts to all windows.
- **Layout:** studio sidebar (project switcher, global search, integration
  status, backup controls) · tabbed work area · hideable Inspector
  (`Cmd+\`) showing links and backlinks for the current selection.
- **Navigation:** command palette (`Cmd+K`), `Cmd+1`–`Cmd+6` studios,
  `Cmd+W` close tab; shortcuts never hijack typing in text fields.
- **Window sessions** (active project, studio, ordered tabs, Inspector
  state) persist and restore on launch.
- **Global search** across records and container contents (FTS5 index,
  rebuildable).

### Integration ports

Browser, Spotify, and VS Code are registered as integration ports with a
typed status model (`unavailable | disconnected | connected | error`).
They start disconnected and make no network calls. The VS Code port is
implemented in Build as a coordinated companion window (open repo/folder/
file with project context, with a fallback when VS Code is absent);
browser and Spotify ports are interface-only for now and never block core
work when unavailable.

## Architecture

```
React frontend (src/)                Rust core (src-tauri/src/)
─────────────────────                ──────────────────────────
shell/      App frame, sidebar,      commands/   thin Tauri command layer (231 commands)
            tabs, Inspector,         core/       services + repositories (37 modules)
            command palette
studios/    plan · create ·          error.rs    typed error taxonomy (mirrored in TS)
            research · build ·       window.rs   multi-window manager
            operate · deliver
workspace/  per-window context
core-api/   the single IPC door (client.ts), events, wire types
design/     CSS design tokens + shell styles (plain CSS, no UI framework)
```

Rules enforced throughout:

- Layering: `commands → core services → repositories`. The frontend's only
  IPC door is `src/core-api/client.ts`; core-api only imports Tauri's API.
- Studios register centrally in `src/studios/index.ts`; no studio imports
  another studio.
- Typed errors on both sides: Validation, NotFound, Conflict,
  PermissionDenied, Io, Db, Migration, IntegrationUnavailable, Cancelled.
- Identifiers are UUIDv7 text; timestamps are integer unix-ms (UTC);
  ordering uses integer gap positions.
- Numbered, forward-only SQL migrations (`0001`–`0016`) with an automatic
  safety copy before each migration.

## Data, privacy, and safety

- **One local database.** All structured data lives in a single SQLCipher
  database in the app-data directory (WAL, foreign keys on). The 256-bit
  database key is generated once and stored in the macOS Keychain
  (service `NgWorkbench`); it never touches the database, logs, or source
  control. Losing the Keychain key makes the database unrecoverable —
  keep encrypted exports.
- **File-backed content.** Notes, documents, slides, spreadsheets, and
  canvases are real files in your project folders, referenced by relative
  paths. The database holds metadata only, so your content stays usable
  outside the app, and relocating a project is a single root-path update.
- **No permanent deletes from the app.** Files go to an app-managed Trash
  and records are soft-deleted (restorable).
- **Backups:** encrypted export / validate / two-step restore from the
  sidebar. Exports need the same Keychain key.
- **Local-only by design (D-038):** no server, sync engine, outbox, or
  network code. An earlier client/server design was cancelled before
  execution; the history is preserved in `docs/RELOCALIZATION-PLAN.md`.

## Requirements

- macOS 13.0 or later (Ventura 13.7.8 Intel used for development)
- Node 24+ and npm 11+
- Rust 1.89+ (stable) and Xcode Command Line Tools

SQLCipher is built with the macOS CommonCrypto backend — no
Homebrew/OpenSSL needed. A test asserts the bundled SQLite is ≥ 3.54.0.

## Quick start

From `NgWorkbench/`:

```sh
npm install            # install frontend dependencies
npm run tauri:dev      # full app: Vite + Tauri window (primary dev loop)
npm run dev            # browser-only Vite server (IPC unavailable)
```

### Build and test

```sh
npm run build          # typecheck (tsc --noEmit) + Vite production build
npm test               # Vitest suite (47 test files)
npm run test:watch     # Vitest in watch mode
cd src-tauri && cargo test          # Rust suite (33 integration test files)
cd src-tauri && cargo check --all-targets
npm run tauri:build    # production build (bundling/signing not enabled yet)
```

## Repository layout

```
NGSGprojectPad/                  ← this repository root
├── README.md                    ← you are here
├── progress.md                  ← development log / source of truth for status
├── development_plan.md          ← original product vision catalogue
├── docs/
│   ├── ARCHITECTURE.md          ← core architecture and data contracts
│   ├── FULL-APP-PLAN.md         ← full-app scope across all six studios
│   ├── EDITOR-USAGE.md          ← Create studio editor guide
│   ├── BUILD-USAGE.md           ← Build studio guide
│   ├── STUDIO-HANDOFF.md        ← building a studio on this platform
│   ├── DECISIONS.md             ← decision log (D-001…)
│   ├── TRACEABILITY.md          ← requirements → implementation map
│   ├── PHASE-SEQUENCE.md        ← phase/stage sequence
│   ├── RELOCALIZATION-PLAN.md   ← local-only redesign record
│   └── *-plan.md / *-progress.md  studio plans and progress logs
└── NgWorkbench/                 ← the application
    ├── package.json
    ├── index.html, vite.config.ts, tsconfig*.json
    ├── src/                     ← React frontend (see Architecture above)
    └── src-tauri/               ← Rust core
        ├── Cargo.toml           ← rusqlite (bundled SQLCipher), tauri 2, keyring, …
        ├── tauri.conf.json      ← window, CSP, bundle settings
        ├── migrations/          ← 0001_initial.sql … 0016_operate_studio.sql
        ├── src/commands/        ← Tauri command surface
        ├── src/core/            ← services and repositories
        └── tests/               ← Rust integration tests (temp encrypted DBs)
```

## Current limitations

- **Not distributable yet:** `bundle.active` is false (no signing/notarization),
  and the production CSP still allows `'unsafe-inline'` for the Vite dev
  preamble — hardening is scheduled before any distribution.
- **Single machine, manual backups:** there is no sync and no scheduled
  export; an unexported database exists only on this Mac.
- **Operate and Deliver** are incomplete (see Studios table).
- Browser and Spotify integration ports are interfaces only.
- Performance targets for very large projects are not yet set (tracked as
  an open item in `docs/ARCHITECTURE.md`).

## Documentation map

| Document | Contents |
|---|---|
| `docs/ARCHITECTURE.md` | Components, module rules, persistence, files, backup, threat review |
| `docs/FULL-APP-PLAN.md` | Scope of all six studios and the three integration ports |
| `docs/DECISIONS.md` | Numbered decision record behind the design |
| `docs/TRACEABILITY.md` | Requirement-to-code/test traceability |
| `docs/STUDIO-HANDOFF.md` | How to build a new studio; verification and security notes |
| `docs/RELOCALIZATION-PLAN.md` | Cancellation of the hosted design; local-only model |
| `docs/PHASE-SEQUENCE.md` | Client phases and cancelled server workstream (history) |
| `docs/SERVER-OPERATIONS.md`, `docs/S1-INSTALL-PLAN.md` | Preserved history of the cancelled server plan — not executed |
| `progress.md` | Running development log with per-slice verification numbers |

Per-studio plans and progress logs live alongside these
(`docs/build-studio-*.md`, `docs/research-studio-*.md`,
`docs/editors-upgrade-plan.md`, `docs/operate-studio-plan.md`,
`docs/deliver-studio-plan.md`).
