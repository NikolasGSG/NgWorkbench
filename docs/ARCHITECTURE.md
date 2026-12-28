# NgWorkbench — Core Workspace Architecture

Phase 1 artifact · 2026-12-28 · Status: PROPOSED — awaiting owner approval
Scope: shared workspace platform only (master-instruction phases 0–6). No specialist studio features are designed or built here.

Legend: **[C]** = confirmed decision (see DECISIONS.md D-xxx). **[P-xx]** = proposal awaiting owner approval. **[O-xx]** = open item deferred to a later phase. Nothing marked [P] may be implemented as settled until approved.

## 1. Purpose and milestone scope

One project-centered workspace that can later host six studios — Plan, Create, Research, Build, Operate, Deliver — without tight coupling between them. This milestone delivers: the desktop shell, workspace navigation and context, the shared project/artifact domain, persistence contracts, filesystem boundary, search contract, typed integration ports (browser, Spotify, VS Code — interfaces only), backup/recovery boundaries, settings, and the verification/handoff record.

Explicitly out of scope: document/slide/spreadsheet editors, whiteboards, browser engine choice or page loading, Spotify connection, VS Code embedding or launch, specialist studio features, sync/collaboration, AI. [C: D-003]

## 2. Baseline and validation

Baseline [C: D-002]: Tauri 2, React, TypeScript, SQLite; Intel x86_64; macOS 13.0 minimum; English UI; single user; local-first/offline.

Validation against the confirmed environment (macOS 13.7.8 Intel, CLT clang 15, Node v24.24.0, npm 11.21.3, Rust 1.101.0 stable, git 2.45.1):

| Check | Result |
|---|---|
| Tauri 2 minimum macOS (10.15) vs Ventura 13 | Compatible |
| Tauri 2 multi-window (WebviewWindow) | Supported; basis for [P-01] |
| React 19 in Ventura WKWebView (Safari 16.6 engine) | Compatible; UI must avoid CSS/JS features newer than Safari 16.6 |
| Vite 7 requires Node ≥20.19/22.12; Node 24 installed | Compatible |
| Rust 1.101 vs Tauri 2 MSRV | Compatible |
| rusqlite bundled SQLite compiles with CLT clang 15 | Compatible (cc build) |
| Deployment target 13.0 | To be set in Phase 2 via `MACOSX_DEPLOYMENT_TARGET=13.0` and `tauri.conf.json` minimumSystemVersion; behaviour on 13.0 itself unverified [C: D-010] |
| SQLCipher build with CLT on Ventura (encrypted SQLite, owner-required [C: D-013]) | NOT yet tested — rusqlite bundled-sqlcipher + FTS5 and crypto backend (CommonCrypto vs OpenSSL) to verify at Phase 2 dependency approval [O-10] |

No conflict found between the baseline and the approved scope/toolchain. Exact dependency versions will be proposed for approval at Phase 2 start (no installation before approval).

Toolchain [C: D-007]: Vite + React 19 + TypeScript 5.x; npm; plain CSS with custom properties (no UI framework); rusqlite with bundled SQLite; versioned SQL migrations via `PRAGMA user_version`; Vitest + cargo test.

## 3. Component map

```
┌────────────────────────── NgWorkbench app (one process) ──────────────────────────┐
│                                                                                    │
│  Window 1..N  (Tauri WebviewWindow, WKWebView) [C: D-014]                              │
│  ┌────────────────────── React frontend (per window) ──────────────────────────┐   │
│  │ shell        frame, global navigation, tabs, inspector, command entry       │   │
│  │ workspace    active-project context, open/recent items, window session      │   │
│  │ studios      plan | create | research | build | operate | deliver           │   │
│  │              (registered modules; placeholders in Phase 2)                  │   │
│  │ design       field-station tokens + shared components                       │   │
│  │ core-api     typed IPC client + event subscriptions — ONLY door to backend  │   │
│  └──────────────────────────────────┬──────────────────────────────────────────┘   │
│                        Tauri commands / events (typed contracts)                   │
│  ┌──────────────────────────────────┴──────────────────────────────────────────┐   │
│  │ Rust core                                                                   │   │
│  │  commands   thin IPC adapters (validation + DTO mapping only)               │   │
│  │  services   project domain · artifact graph · persistence (SQLite,          │   │
│  │             migrations, repositories) · filesystem (roots, relative refs,   │   │
│  │             watcher boundary, Trash) · search/index · backup/recovery ·     │   │
│  │             settings · events (broadcast to all windows)                    │   │
│  │  ports      integration port registry: browser · Spotify · VS Code          │   │
│  │             (typed interfaces + status; NO implementations this milestone)  │   │
│  └──────────────────────────────────┬──────────────────────────────────────────┘   │
└─────────────────────────────────────┼──────────────────────────────────────────────┘
                                      │
                 SQLite DB (~/Library/Application Support/NgWorkbench/) [C: D-008]
                 User-owned project folders (ordinary Finder folders) [C: D-011]
```

Responsibilities and non-responsibilities:

| Component | Owns | Explicitly does NOT own |
|---|---|---|
| Desktop shell (Rust setup + React shell) | Window lifecycle, navigation frame, tabs, inspector, command entry, studio hosting | Studio content, business rules |
| Workspace context | Active project per window, open/recent items, window session persistence | Data storage (reads via core-api) |
| Project domain | Projects, categories, templates, phases, milestones, tasks, notes metadata, file refs, time entries, tags, decisions; validation rules | File bytes, editor formats |
| Artifact graph | Typed links between any items; backlink queries; broken-link detection | Studio-specific link semantics |
| Persistence | SQLite access, migrations, repositories, transactions, soft-delete filtering | Schema decisions without approved migration |
| Filesystem service | Project roots, relative refs, relocation, watcher boundary, metadata index, Trash moves, import destination enforcement | Permanent deletion; access outside approved roots |
| Search/index | Full-text contract over shared record types, index maintenance | Studio-internal content formats (exposes indexable-text contract) |
| Integration ports | Connection state, permissions, errors, timeouts, unavailable behaviour, user-visible status | Actual browser/Spotify/VS Code behaviour (later, approved roadmaps) |
| Backup/recovery | Dated backups, validation, restore with confirmation, export boundary | Schedule/retention values [O-01] |
| Settings | User preferences (theme, motion, workspace defaults) | Per-project data (belongs to domain) |
| Events | Mutation/file/integration broadcasts to all windows | UI state decisions |
| Design system | Field-station tokens, ruled rows, status shapes+text, motion rules | Final workspace layout details [O-02] |
| Studio modules | Their own views/editors (future); register via manifest | Direct DB/FS access; imports of other studios |

## 4. Module dependency rules

1. Studios → core-api + design system + workspace context only. **No studio → studio imports.** Cross-studio interaction happens through artifact references and navigation contracts.
2. core-api is the single IPC boundary: no component calls Tauri `invoke`/`listen` directly.
3. Rust layering: `commands → services → repositories`. Domain logic is pure (no Tauri, no I/O) so it is unit-testable with `cargo test`. Commands contain no business logic.
4. The filesystem service is the only OS-file access point for app-managed operations. Integration ports are the only external-process/network boundary (inert this milestone).
5. Persistence is the only database access point; migrations are the only schema-change path.
6. Backend is the source of truth; frontend state is a cache refreshed by events. All mutations go through commands.
7. A studio module registers a manifest (id, title, navigation entries, routes, creation actions). The shell hosts manifests without knowing studio internals; adding a studio must not require core changes.

Proposed code organization [P-02] (scaffolded in Phase 2, after approval):

```
NgWorkbench/
├── package.json · vite.config.ts · tsconfig.json · index.html
├── src/
│   ├── shell/          # frame, navigation, tabs, inspector, command entry
│   ├── workspace/      # context, window session, recent items
│   ├── studios/        # plan/ create/ research/ build/ operate/ deliver/ (manifest + placeholder)
│   ├── core-api/       # typed command client + event subscriptions
│   ├── design/         # tokens.css, shared components
│   └── main.tsx
├── src-tauri/
│   ├── Cargo.toml · tauri.conf.json · build.rs · capabilities/
│   └── src/
│       ├── lib.rs/main.rs   # setup, window manager, command registration
│       ├── commands/        # thin adapters
│       ├── core/            # domain/ graph/ persistence/ files/ search/
│       │                    # integrations/ backup/ settings/ events/
│       └── error.rs         # typed error taxonomy [P-11]
└── (Vitest tests beside frontend code; Rust unit + integration tests in src-tauri)
```

Single Rust crate with modules (not a multi-crate workspace) for now; split later only if a concrete need appears. [P-02]

## 5. Multi-window workspace model [C: D-014]

Requirement confirmed [C: D-005]; model approved as proposed [C: D-014]. Restoration rules and shortcut details remain Phase 4 items [O-02].

- One app process; N windows, each a **full workspace** (sidebar 232 px, work area, hideable inspector 300 px per the design guide).
- Each window has an independent workspace context: its own active project, open tabs, inspector state, and studio view. Underlying data is shared.
- Single SQLite writer (WAL) in the Rust core; every committed mutation broadcasts an event; **all windows refresh affected records** — no divergent copies of the same task/artifact.
- Window session (active project, open tabs, layout) persisted per window and restored on launch. Restoration rules and limits finalized in Phase 4 [O-02].
- Opening an artifact: default = tab in the current window; explicit "Open in new window" action; opening an already-open item focuses its existing tab/window. [C: D-014]
- Standard macOS Window menu; new-window command. Shortcut map proposed in Phase 4 [O-02].
- Closing the last window quits the app (standard macOS behaviour may be revisited in Phase 4). [C: D-014]

## 6. Data flows

- **Mutation:** UI action → core-api command → validation → service transaction → repository → SQLite commit → event broadcast → every window updates its cache. Failures return typed errors; no partial writes.
- **Query:** UI → query command → repository read → typed DTO → UI. Lists/views are projections of the same records (list and Kanban never duplicate data).
- **File change (Finder):** watcher (Phase 5) → filesystem service reconciliation → metadata index update → event → UI. Moved/missing/duplicate handling rules approved before implementation [O-03].
- **Search:** query → search service (FTS5 [P-06]) → typed artifact references + snippets → navigation contract opens the record in context.
- **Integration status:** port registry → status events → UI indicators. Core operations never block on port availability.
- **Relocation:** owner updates one root-path setting → filesystem service validates → rescans → reports differences; relative references unchanged (section 8).

## 7. Persistence and data contracts

- Database file: `~/Library/Application Support/NgWorkbench/ngworkbench.db` (filename proposed) [C: D-008, P-04]. Outside synced folders. WAL mode, `foreign_keys=ON`, busy timeout; single writer connection managed by persistence. [P-08]
- **Encryption at rest: SQLCipher required** [C: D-013]. The database is encrypted (page-level AES-256). Key management (storage, derivation, rotation, loss behaviour) is open [O-09]; the build approach (rusqlite bundled-sqlcipher + FTS5, CommonCrypto/OpenSSL backend, no Homebrew) must be verified at Phase 2 dependency approval [O-10]. Backups are encrypted copies; restore requires the same key. No plaintext data exists yet, so there is no migration risk.
- **Migrations:** numbered SQL files embedded in the binary; `PRAGMA user_version` tracks schema version; automatic safety copy before any migration; forward-only; destructive steps require explicit owner approval; migration-from-v1 tests required (Phase 3). [C: D-007]
- **Identifiers:** UUIDv7 (time-ordered) stored as TEXT primary keys. [P-04 — final format decided in Phase 3]
- **Timestamps:** INTEGER unix milliseconds, UTC. [P-04]
- **Soft delete:** `deleted_at` column on deletable records; trash views filter on it; purge/retention policy undecided [O-04, Phase 5]. Physical files go to macOS Trash only — the app never permanently erases files. [C: D-011, P-12]
- **Author content is file-backed:** notes are Markdown files inside the project folder; the DB row holds metadata + relative path. Future documents/slides/spreadsheets follow the same rule in documented formats. The DB is never the only copy of authored content. [C: D-011, D-015]
- **Entities to implement in Phase 3** (shared, studio-neutral): category, template, project, phase, milestone, task (parent_task_id, estimate, status, priority, dates), task_dependency, checklist_item, note (metadata), file_ref (relative path, name, size, mtime), time_entry (start, end, comment; task or project), tag + taggings (project/task/note), decision_log, artifact_link, settings, window_session. Estimates, actual time, and dependencies exist from the first schema. [C: D-011]
- **Artifact graph [C: D-016]:** one typed edge table `artifact_link(source_id, source_type, target_id, target_type, relation, created_at)` covering all cross-item links (task↔note↔file↔milestone↔decision↔future studio artifacts), with backlink queries and broken-target detection. Alternative (per-type join tables) rejected for extensibility; representation approved, schema detail finalized in Phase 3.
- **Settings [P-07]:** key/value table in the DB (theme, reduce-motion override, workspace defaults). Single source of truth; no scattered config files.
- **Ordering:** explicit integer order columns with a gap strategy (detail in Phase 3).

## 8. File ownership, relative paths, relocation

- Each project has one user-chosen root folder (absolute path stored once). All `file_ref` paths are relative POSIX paths under that root. [C: D-011]
- **Relocation:** moving a project folder requires updating only the root-path setting. The service then validates the new root, rescans, and reports missing/changed files; references and data are not rewritten. [C: D-011]
- App-managed file operations are confined to registered project roots and user-selected import/export destinations; paths are canonicalized and checked against the root (no traversal outside it).
- Watcher boundary: per-root subscription, debounced events (created/modified/removed/renamed). Handling rules for moved/renamed/missing/duplicate files are owner-approved before implementation (Phase 4/5) [O-03].
- Import: every imported file gets an explicit destination choice; collision rules approved before implementation [O-03].
- Deletion: app records soft-deleted; physical files moved to the macOS Trash. Never permanent erase. [C: D-011]

## 9. Local-first / offline behaviour

- Every core capability (projects, planning records, notes metadata, files, search, navigation, backup/restore, settings) works with no network. [C: D-002/D-011]
- No telemetry, analytics, accounts, or remote calls in the core. Fonts (Bitter, IBM Plex Sans) and Tabler icons ship bundled.
- Integrations are optional, explicitly online, and user-initiated; when unavailable they show status and never block core work. [C: D-003]

## 10. Integration ports (interfaces only — no implementations)

Common port contract [P-11 status model]: `id`, display name, `status ∈ {unavailable, disconnected, connected, error}`, permission scope, capabilities, last error, timeout policy. Connect/disconnect are future explicit user actions. The registry starts every port as unavailable/disconnected; **this milestone makes no network calls, launches no external apps, and loads no web pages.**

| Port | Contract defines | Hard constraints recorded |
|---|---|---|
| BrowserPort | Abstract navigate/capture/download/save-to-project surface; isolation boundary (separate webview + data store when implemented) | Engine UNDECIDED. WKWebView on Ventura receives no WebKit updates and is not evidence of Chrome parity (vision plan). Any engine/packaging choice requires feasibility validation + owner approval, and may impact the baseline — ask first. [O-05] |
| SpotifyPort | Companion control surface (play/pause/skip/volume/now-playing metadata), attribution, offline/unavailable states | Compliant companion only; OAuth + Premium eligibility + current developer-policy verification before implementation; no music content retention; never a competing player. [O-06] |
| VsCodePort | Handoff: open repo/folder/file with project+task context; return-navigation reference; availability detection (installed/running) with fallback | Coordinated companion window model; no embedding claim without validated feasibility/licensing/security; optional extension bridge undecided. [O-07] |

Future secrets (e.g., Spotify tokens) go to the macOS Keychain — never the DB, logs, or progress.md. [P-09]

## 11. Backup, recovery, and undo boundaries

- BackupService interface: create (SQLite online-backup API, dated filename), list, validate (integrity check + content/date preview), restore (explicit confirmation + pre-restore safety copy; never silent replacement), export to a user-chosen destination. Implemented in Phase 5.
- Schedule, retention, default location: owner-approved values required before implementation [O-01].
- Undo: command-level journal boundary; scope and duration owner-approved in Phase 5 [O-04].
- Crash recovery: WAL durability + transactional mutations; future editors receive an autosave contract; stale-timer detection belongs to the future Plan studio.

## 12. Error and recovery boundaries

- Typed error taxonomy [P-11]: `Validation, NotFound, Conflict, PermissionDenied, Io, Db, Migration, IntegrationUnavailable, Cancelled` — serialized across IPC as code + human-readable message. UI shows icon + text (error #9A3B2F), never colour alone.
- Every mutation is atomic; file writes use temp+rename where applicable; watcher reconciliation heals index drift.
- Broken artifact links surface as a "missing target" state, never a crash.
- Unsaved / loading / error / recovery states are first-class UI contracts (Phase 4).

## 13. Search and indexing contract

- FTS5 (available in bundled SQLite) over projects, tasks, notes, and file names; future studio content participates via an indexable-text contract. [P-06] FTS5 availability in the SQLCipher build must be verified [O-10].
- Index maintained incrementally on mutation events; explicit rebuild command; results are typed artifact references with snippets. Ranking/inclusion rules approved in Phase 5 [O-08].

## 14. Initial threat and privacy review

| Area | Assessment / rule |
|---|---|
| Trust model | Single local user; the macOS account is the security boundary; no app auth by design [C] |
| Data at rest | **DB encrypted with SQLCipher (owner-required)** [C: D-013]; project files remain ordinary unencrypted files. Key management open [O-09]; key loss makes the DB unrecoverable — explicit user warning required. Backups are encrypted copies |
| Backups | Equivalent copies of the DB — destination warnings (e.g., synced folders) shown at export time |
| Secrets | None today; future integration tokens → macOS Keychain; never in DB/logs/progress.md [P-09] |
| WebView | App UI loads bundled local assets only; strict CSP; no remote code/eval. Future browser content isolated in a separate webview + data store (decision pending) [O-05] |
| IPC | Commands validate ids/paths; no arbitrary shell execution; future VS Code launch uses a fixed approved mechanism with user consent |
| Imports | Untrusted files never auto-executed; opening delegated to OS apps |
| OS risk | Ventura no longer receives Apple security updates (vision plan) — recorded; app minimizes exposure (offline default, no listening services) |
| Diagnostics | Privacy-safe logging; no content dumps; reviewed in Phase 6 |

## 15. Shared vs studio-specific split

Shared core owns: projects/categories/templates, phases/milestones/tasks, artifact graph, file registry + filesystem boundary, search, navigation/context, settings, backup/recovery, integration ports, design system. Studios own: their editors, specialist views, and domain extensions — built later against these contracts, reusing core services, never creating data silos. The Plan studio's full Asana-class parity (vision Stage 1) is a later roadmap, not this milestone.

## 16. Phase 2–6 build mapping

| Phase | Builds on this architecture |
|---|---|
| 2 | Shell + window manager + studio manifests/placeholders + core-api skeleton + design tokens; documented dev/test commands |
| 3 | Domain entities + artifact graph + persistence + versioned migrations + tests (creation, update, integrity, restart, migration) |
| 4 | Navigation, active-project context, tabs, inspector, recent/open items, command entry, cross-studio links, state persistence |
| 5 | Filesystem service (roots, relocation, watcher, Trash), search implementation, integration port registry + status UI, backup/recovery boundary implementation |
| 6 | Verification vs acceptance gates, requirements→component→test matrix, studio handoff guide, hardening review |

## 17. Proposal and open-question register

Proposals P-01, P-03, P-05 are APPROVED (D-014…D-016); P-10 is superseded by the owner's SQLCipher requirement (D-013). Remaining proposals (P-02, P-04, P-06, P-07, P-08, P-09, P-11, P-12) and open items (O-01…O-10) are listed with rationale and status in **DECISIONS.md** and require owner approval or explicit deferral — none is treated as settled. Requirement coverage is tracked in **TRACEABILITY.md**.