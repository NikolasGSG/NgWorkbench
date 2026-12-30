# NgWorkbench — Core Workspace Architecture

Phase 1 artifact · 2026-12-28 · Status: APPROVED — D-014…D-016 + D-027 (all proposals); CR-001 D-017…D-020 + ADR-001; action D decisions D-021…D-027 added 2026-12-28 15:00. Phase 2 ACCEPTED (D-029, 2026-12-28 19:15); Phase 3 ACCEPTED (D-031); Phase 4 ACCEPTED (D-033); Phase 5 ACCEPTED (D-035); Phase 6 ACCEPTED (D-036, 2026-12-29) — client milestone Phases 0–6 COMPLETE. Server workstream S1–S5 not started (separately gated). **[RELOCALIZED by D-038 (2026-12-29): hosted model superseded; local-only target — see docs/RELOCALIZATION-PLAN.md. Code reshaping pending separate approval.]**
Scope: shared workspace platform only (master-instruction phases 0–6). No specialist studio features are designed or built here.

Legend: **[C]** = confirmed decision (see DECISIONS.md D-xxx). **[P-xx]** = proposal reference. **[O-xx]** = open item deferred to a later phase. As of 2026-12-28 15:00 (D-027), P-02/P-04/P-06/P-07/P-09/P-11/P-12 are APPROVED — inline [P-xx] markers for these refer to approved decisions (see DECISIONS.md). P-01/P-03/P-05 approved earlier (D-014…D-016); P-08/P-10 superseded.

## 1. Purpose and milestone scope

One project-centered workspace that can later host six studios — Plan, Create, Research, Build, Operate, Deliver — without tight coupling between them. This milestone delivers: the desktop shell, workspace navigation and context, the shared project/artifact domain, persistence contracts, filesystem boundary, search contract, typed integration ports (browser, Spotify, VS Code — interfaces only), backup/recovery boundaries, settings, and the verification/handoff record.

Explicitly out of scope: document/slide/spreadsheet editors, whiteboards, browser engine choice or page loading, Spotify connection, VS Code embedding or launch, specialist studio features, multi-user collaboration, AI. [C: D-003] Single-user offline sync with the authoritative host IS in scope per CR-001 (D-017/D-018); the server workstream is defined in §§18–20 and docs/PHASE-SEQUENCE.md.

## 2. Baseline and validation

Client baseline [C: D-002, partially superseded by ADR-001]: Tauri 2, React, TypeScript, SQLite (local SQLite is now a NON-AUTHORITATIVE cache, D-018); Intel x86_64; macOS 13.0 minimum; English UI; single user; offline-capable per D-018.

Host baseline **[SUPERSEDED by D-038, 2026-12-29 — historic]** [C: D-017/D-019/D-020/D-022/D-023]: dedicated Lenovo ThinkPad (i5-3230M, 4 GB RAM, 224 GB SSD); Debian 13 trixie minimal [C: D-022 — install approval still gated]; minimal authenticated app API (Rust + axum + rusqlite 0.44.0 bundled-sqlcipher, TCP 8790 tailnet-only [C: D-023; rusqlite version corrected 0.41→0.44.0 by D-028]) + server-local SQLCipher SQLite; Tailscale overlay for private/remote reach; no public exposure. Host is treated as unreliable (docs/SERVER-OPERATIONS.md).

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
| SQLite server-side pattern (app API + server-local SQLite) | Endorsed by official SQLite guidance (sqlite.org/whentouse.html §1 "Server-side database", checklist rule 1 nota bene); direct multi-computer file access over network shares warned against (corruption) — matches CR-001 SMB prohibition. Documentation fact, not laptop-tested |
| WAL over network filesystem | Not supported — all processes must be on the same host (sqlite.org/wal.html §1). Server DB is opened only by the host service. Documentation fact |
| SQLite WAL-reset bug + CVE-2026-119375 | WAL-reset fixed 3.51.3 (sqlite.org/wal.html §11); **RUSTSEC-2026-0459/CVE-2026-119375 requires SQLite ≥ 3.54.0** [C: D-021]. Concrete pin: rusqlite 0.44.0 / libsqlite3-sys 0.41.0 `bundled-sqlcipher` → sqlcipher-src =421.0.0 = SQLCipher 4.21.0 / SQLite 3.54.1 (patched) [C: D-028 corrects the earlier "0.41.x" label — O-10 proved 0.41.1 bundles SQLite 3.53.4]. Client build VERIFIED [O-10 ✓ 2026-12-28 17:28: runtime SQLite 3.54.1, SQLCipher 4.21.0 community, FTS5 + wrong-key ok]; Linux server build [O-11] at S2 |
| Tailscale (WireGuard mesh, NAT traversal, no port forwarding; Personal $0, unlimited devices, ≤6 users) | Verified against tailscale.com/kb/1151 + /pricing 2026-12-28; third-party coordination service approved [C: D-020]. NOT yet installed/tested |
| SQLCipher build on Linux host (server) | NOT yet tested [O-11] |
| Linux distro support on i5-3230M/4 GB | Debian 13 trixie CONFIRMED [C: D-022] — amd64 baseline x86-64 (v1) supports Ivy Bridge (debian.org/releases; lwn.net/Articles/1046319; packages.debian.org/trixie/x86-64-v2-support). Documentation fact; install approval still separate; nothing installed |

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
│  │  services   project domain · artifact graph · persistence (cache DB,        │   │
│  │             outbox, migrations, repositories) · sync engine · filesystem    │   │
│  │             (roots, relative refs, watcher boundary, Trash) · search/index  │   │
│  │             · backup/recovery · settings · events (broadcast to windows)    │   │
│  │  ports      integration port registry: browser · Spotify · VS Code          │   │
│  │             (typed interfaces + status; NO implementations this milestone)  │   │
│  └──────────────────────────────────┬──────────────────────────────────────────┘   │
└─────────────────────────────────────┼──────────────────────────────────────────────┘
                                      │
        Client local store (NON-AUTHORITATIVE) [C: D-018; D-008 re-scoped]
        SQLCipher cache DB + durable outbox + conflict journal + sync cursor
        (~/Library/Application Support/NgWorkbench/, outside synced folders)
        User-owned project folders (ordinary Finder folders; working copies) [C: D-011]
                                      │
                      sync engine: push outbox / pull changes (§19)
                                      │
                 Tailscale overlay — WireGuard, E2E encrypted [C: D-020]
                 private LAN + remote; NO public ports/listeners/DNS
                                      │
┌─────────────────────────────────────┴──────────────────────────────────────────────┐
│ Dedicated host: Lenovo ThinkPad · supported Linux [C: D-017/D-019; distro O-12]     │
│   minimal app API service (authenticated; binds tailnet address only) (§18)         │
│   server-local SQLCipher SQLite = AUTHORITATIVE shared DB (single writer)           │
│   file-backup store (copies pushed from client) · DB backups · health endpoint (§20)│
│   Tailscale node · OS security updates · NOTHING else approved                      │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

Responsibilities and non-responsibilities:

| Component | Owns | Explicitly does NOT own |
|---|---|---|
| Desktop shell (Rust setup + React shell) | Window lifecycle, navigation frame, tabs, inspector, command entry, studio hosting | Studio content, business rules |
| Workspace context | Active project per window, open/recent items, window session persistence | Data storage (reads via core-api) |
| Project domain | Projects, categories, templates, phases, milestones, tasks, notes metadata, file refs, time entries, tags, decisions; validation rules | File bytes, editor formats |
| Artifact graph | Typed links between any items; backlink queries; broken-link detection | Studio-specific link semantics |
| Persistence (client) | Cache DB access, durable outbox, migrations, repositories, transactions, soft-delete filtering | Authoritative state (server owns it); schema decisions without approved migration |
| Sync engine (client) | Outbox push/pull scheduling, base-revision checks, conflict journal, sync-state events | Conflict auto-resolution (owner reviews journal); a second authoritative store |
| Host API service (server) | Authenticated request handling, atomic applies, authoritative SQLCipher DB, server migrations, health endpoint, file-backup intake | Client UI; direct DB-file access by clients; any non-approved service |
| Filesystem service | Project roots, relative refs, relocation, watcher boundary, metadata index, Trash moves, import destination enforcement | Permanent deletion; access outside approved roots |
| Search/index | Full-text contract over shared record types, index maintenance | Studio-internal content formats (exposes indexable-text contract) |
| Integration ports | Connection state, permissions, errors, timeouts, unavailable behaviour, user-visible status | Actual browser/Spotify/VS Code behaviour (later, approved roadmaps) |
| Backup/recovery | Dated DB backups (server), file backups (client→host), validation, restore with confirmation, export boundary | Schedule/retention values [O-01 partially addressed, O-13] |
| Settings | User preferences (theme, motion, workspace defaults) | Per-project data (belongs to domain) |
| Events | Mutation/file/integration broadcasts to all windows | UI state decisions |
| Design system | Field-station tokens, ruled rows, status shapes+text, motion rules | Final workspace layout details [O-02] |
| Studio modules | Their own views/editors (future); register via manifest | Direct DB/FS access; imports of other studios |

## 4. Module dependency rules

1. Studios → core-api + design system + workspace context only. **No studio → studio imports.** Cross-studio interaction happens through artifact references and navigation contracts.
2. core-api is the single IPC boundary: no component calls Tauri `invoke`/`listen` directly.
3. Rust layering: `commands → services → repositories`. Domain logic is pure (no Tauri, no I/O) so it is unit-testable with `cargo test`. Commands contain no business logic.
4. The filesystem service is the only OS-file access point for app-managed operations. The sync engine is the only core network boundary (host API over Tailscale); integration ports remain the external-process boundary (inert this milestone).
5. Persistence is the only database access point; migrations are the only schema-change path.
6. The SERVER database is the source of truth for shared records [C: D-017]; the client backend owns the non-authoritative cache + outbox; frontend state is a cache refreshed by events. All mutations go through commands; shared-record authority is confirmed by sync.
7. A studio module registers a manifest (id, title, navigation entries, routes, creation actions). The shell hosts manifests without knowing studio internals; adding a studio must not require core changes.

Approved code organization [C: D-027/P-02] (scaffolded in Phase 2):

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
- Single writer (WAL) on the client cache DB in the Rust core; every committed local mutation broadcasts an event; **all windows refresh affected records** — no divergent copies of the same task/artifact. Cross-device consistency comes from the sync engine (server authoritative) [C: D-017/D-018].
- Window session (active project, open tabs, layout) persisted per window and restored on launch. Restoration rules and limits finalized in Phase 4 [O-02].
- Opening an artifact: default = tab in the current window; explicit "Open in new window" action; opening an already-open item focuses its existing tab/window. [C: D-014]
- Standard macOS Window menu; new-window command. Shortcut map proposed in Phase 4 [O-02].
- Closing the last window quits the app. [C: D-014, confirmed D-032]
- **O-02 details [C: D-032, 2026-12-29]:** tabs are per-window ordered artifact tabs (project/task/note), separate from studio sidebar selection; re-opening focuses the existing tab; closing activates the right neighbour, else left, else none. Shortcuts: Cmd+K command entry, Cmd+1–6 studios, Cmd+W close active tab, Cmd+\ inspector, Cmd+Shift+N new window (non-palette shortcuts yield to text fields). Session restoration is logical (active project/studio, ordered tabs + active tab, inspector state from `window_session`), all windows, with deleted-target dropping and corrupt-state fallback; window geometry is not restored in Phase 4. Default open focuses the existing tab/window across windows; explicit "Open in New Window" (session seeded in the DB before the window is created) is the only duplicate path.

## 6. Data flows

- **Mutation:** UI action → core-api command → validation → service transaction → repository → cache DB commit + outbox enqueue (same transaction) → event broadcast → every window updates. Failures return typed errors; no partial writes. [C: D-018]
- **Sync (push):** sync engine → authenticated API over Tailscale → server validates base revision → atomic apply to authoritative DB → ack with new revision → client marks outbox entry synced. Stale base → rejection → conflict journal keeps both versions for owner review. [C: D-018]
- **Sync (pull):** server change cursor → client applies remote changes to cache → event broadcast. Reconnect triggers push-then-pull automatically.
- **Host unreachable:** reads/writes continue from cache + outbox; UI shows offline/pending state; file operations stay local; sync resumes on reachability. No core function blocks on the host. [C: D-018]
- **File backup:** filesystem service detects changed authored files → backup queue → authenticated upload to host when reachable → host stores dated copies; restore host→client only with explicit confirmation. [C: D-018]
- **Query:** UI → query command → repository read → typed DTO → UI. Lists/views are projections of the same records (list and Kanban never duplicate data).
- **File change (Finder):** watcher (Phase 5) → filesystem service reconciliation → metadata index update → event → UI. Moved/missing/duplicate handling rules approved before implementation [O-03].
- **Search:** query → search service (FTS5 [P-06]) → typed artifact references + snippets → navigation contract opens the record in context.
- **Integration status:** port registry → status events → UI indicators. Core operations never block on port availability.
- **Relocation:** owner updates one root-path setting → filesystem service validates → rescans → reports differences; relative references unchanged (section 8).

## 7. Persistence and data contracts

- **Two stores, one authority [C: D-017/D-018, ADR-001] — [SUPERSEDED by D-038: target is ONE local authoritative store (the current cache DB); reshaping per RELOCALIZATION-PLAN Option B]:**
  - **Server (authoritative):** SQLCipher SQLite on the Linux host, opened ONLY by the host API service (single writer, WAL, `foreign_keys=ON`, busy timeout). Clients never open this file directly and never over an SMB/network share. Server-side migrations; version negotiation in §19.
  - **Client (non-authoritative cache):** `~/Library/Application Support/NgWorkbench/` [C: D-008 re-scoped] — cache DB (filename proposed `ngworkbench-cache.db` [P-04]), durable outbox, conflict journal, sync cursor; outside synced folders. WAL single writer locally. Rebuildable from the server (wipe-and-resync path). [P-08 superseded by ADR-001]
- **Encryption at rest: SQLCipher required on BOTH stores** [C: D-013 re-scoped]. Page-level AES-256. Two keys — server DB key in a 0600 service-owned file (+ LUKS [C: D-026]), client cache key in macOS Keychain [C: D-025 approach; generation/rotation/loss-warning/backup-key details finalized before DB implementation, O-09 — **DETAILS FINALIZED D-030 (2026-12-28 20:30): raw 32-byte getrandom key hex in Keychain via keyring apple-native; rotation PRAGMA rekey; key-loss warning + wipe-and-resync; client keys implemented + tested Phase 3**]. Build verification: client [O-10], Linux server [O-11]. **Pin SQLite ≥ 3.54.0** [C: D-021 — RUSTSEC-2026-0459/CVE-2026-119375; concrete pin rusqlite 0.44.0 / libsqlite3-sys 0.41.0 `bundled-sqlcipher` → sqlcipher-src =421.0.0 = SQLCipher 4.21.0 / SQLite 3.54.1; community sqlcipher-src provenance accepted; version label corrected 0.41→0.44.0 by D-028 after O-10 proved 0.41.1 bundles 3.53.4. Client build VERIFIED O-10 ✓ 17:28 (CommonCrypto backend, FTS5, wrong-key rejection); Linux server O-11 at S2]. Backups are encrypted copies; restore requires the matching key. No plaintext data exists yet, so there is no migration risk.
- **Migrations:** numbered SQL files; `PRAGMA user_version` tracks schema version on each store; server migrations run inside the host service, client cache migrations in the app; automatic safety copy before any migration; forward-only; destructive steps require explicit owner approval; migration-from-v1 tests required (Phase 3); server/client schema compatibility handled by version negotiation (§19). [C: D-007, D-017]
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
- Watcher boundary: per-root subscription, debounced events (created/modified/removed/renamed) — **[SUPERSEDED for Phase 5 by D-034: on-demand rescan/reconcile is the watcher boundary this phase (deterministic scan reporting added/changed/missing; missing refs kept and reported, rename = missing+new, duplicates report-only; no background thread or watcher dependency). A live debounced watcher may replace it in a later approved phase.]** Handling rules owner-approved [C: D-034, O-03 resolved].
- Import: every imported file gets an explicit destination choice; collision rules approved before implementation [O-03].
- Deletion: app records soft-deleted; physical files moved to the macOS Trash. Never permanent erase. [C: D-011]

## 9. Offline behaviour (host unreachable) [C: D-018] **[SUPERSEDED by D-038: no host; "offline" is now the normal and only mode — all data local]**

- Every core capability (projects, planning records, notes metadata, files, search, navigation, settings) works with no network: reads from the local cache, writes apply locally and enqueue in the durable outbox. Local cache backup/export works offline; authoritative restore requires the host. [C: D-011/D-018]
- Sync state is first-class UI: synced / pending / offline / conflict. Reconnect triggers automatic push-then-pull; conflicts are journaled with both versions for owner review — never silently resolved.
- No telemetry, analytics, or accounts in the core beyond the approved Tailscale connectivity [C: D-020]. Fonts (Bitter, IBM Plex Sans) and Tabler icons ship bundled.
- Integrations (browser/Spotify/VS Code ports) remain optional, explicitly online, and user-initiated; unavailable ports show status and never block core work. [C: D-003]
- The server is the sole authority; the cache is explicitly non-authoritative and rebuildable. No second authoritative database exists. [C: D-017/D-018]

## 10. Integration ports (interfaces only — no implementations)

Common port contract [P-11 status model]: `id`, display name, `status ∈ {unavailable, disconnected, connected, error}`, permission scope, capabilities, last error, timeout policy. Connect/disconnect are future explicit user actions. The registry starts every port as unavailable/disconnected; **this milestone makes no network calls, launches no external apps, and loads no web pages.**

| Port | Contract defines | Hard constraints recorded |
|---|---|---|
| BrowserPort | Abstract navigate/capture/download/save-to-project surface; isolation boundary (separate webview + data store when implemented) | Engine UNDECIDED. WKWebView on Ventura receives no WebKit updates and is not evidence of Chrome parity (vision plan). Any engine/packaging choice requires feasibility validation + owner approval, and may impact the baseline — ask first. [O-05] |
| SpotifyPort | Companion control surface (play/pause/skip/volume/now-playing metadata), attribution, offline/unavailable states | Compliant companion only; OAuth + Premium eligibility + current developer-policy verification before implementation; no music content retention; never a competing player. [O-06] |
| VsCodePort | Handoff: open repo/folder/file with project+task context; return-navigation reference; availability detection (installed/running) with fallback | Coordinated companion window model; no embedding claim without validated feasibility/licensing/security; optional extension bridge undecided. [O-07] |

Future secrets (e.g., Spotify tokens) go to the macOS Keychain — never the DB, logs, or progress.md. [P-09]

## 11. Backup, recovery, and undo boundaries

- **DB backups (server):** SQLite online-backup API on the host → dated encrypted copies; list, validate (integrity check + content/date preview), restore (explicit confirmation + pre-restore safety copy; never silent replacement). Retention daily keep 14 + weekly keep 8; secondary encrypted copy on the client Mac; monthly restore drill [C: D-024, O-13 resolved]. **[CORRECTION flagged Phase 3, 2026-12-29: the SQLite online-backup API REFUSES SQLCipher-encrypted databases ("backup is not supported with encrypted databases" — it bypasses the page codec). Server DB backups must use a SQLCipher-compatible method (VACUUM INTO / sqlcipher_export / WAL-checkpoint + encrypted file copy). Client safety copies already use checkpoint+copy (verified). Server backup mechanism to be finalized at S4; this wording superseded.]**
- **File backups (client→host):** changed authored files pushed via the authenticated API when reachable; dated copies on the host; retention daily keep 14 + weekly keep 8 [C: D-018]. Restore host→client only with explicit confirmation.
- **Client cache:** rebuildable from the server; local export boundary retained for portability.
- BackupService interface (create/list/validate/restore/export) implemented in Phase 5 per docs/PHASE-SEQUENCE.md; DB retention/secondary destination/drill cadence per [C: D-024]; file retention per [C: D-018].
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
| Trust model | Single user; client macOS account + authenticated service boundary (per-device API tokens); server least-privilege service account; clients never open the authoritative DB file [C: D-017/D-020] |
| Data at rest | **Server DB + client cache encrypted with SQLCipher** [C: D-013 re-scoped]; project files remain ordinary unencrypted files (host disk encryption LUKS APPROVED [C: D-026], applied at the gated install). Two keys — approach approved [C: D-025]: server 0600 key file, client Keychain; details before DB impl [O-09]; key loss makes the store unrecoverable — explicit user warning required. Backups are encrypted copies |
| Backups | Equivalent copies of the DB — destination warnings (e.g., synced folders) shown at export time |
| Secrets | API device tokens: client secret in macOS Keychain [P-09 scope]; server stores token hashes only; Tailscale auth keys handled by Tailscale; never in DB/logs/progress.md/source control. Future integration tokens → Keychain |
| WebView | App UI loads bundled local assets only; strict CSP; no remote code/eval. Future browser content isolated in a separate webview + data store (decision pending) [O-05] |
| IPC | Commands validate ids/paths; no arbitrary shell execution; future VS Code launch uses a fixed approved mechanism with user consent |
| Imports | Untrusted files never auto-executed; opening delegated to OS apps |
| OS risk | Ventura no longer receives Apple security updates (vision plan) — recorded; client exposes no listening services. Host: Windows 10 EOL resolved by switch to supported Linux [C: D-019]; distro support verification pending [O-12]; host runs only approved minimal services |
| Network exposure | API binds to the Tailscale address only; host firewall default-deny inbound, limited to tailnet + the one approved port; NO public port forwarding, public listener, public DNS, or remote-access software beyond approved Tailscale [C: D-020]; WireGuard E2E encryption in transit |
| Third parties | Tailscale coordination service (account required) approved [C: D-020]; traffic is P2P encrypted (relay fallback exists); no other cloud/telemetry/AI without asking |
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

CR-001 supersession: the master-instruction phase prompts assuming a local authoritative SQLite (Phases 3/5/6) are superseded by **docs/PHASE-SEQUENCE.md**, which adds the server workstream (S1–S5) and keeps every owner approval gate. Phase 1 proposals all approved (D-027). Phase 2 ACCEPTED by owner (2026-12-28 19:15, D-029; scaffold + O-10 client verification, D-028). **Phase 3 client data contracts + migrations + graph + outbox + sync IMPLEMENTED + verified (2026-12-29 15:21, D-030 approvals): cargo test 46/46 (+1 ignored live-Keychain), vitest 16/16, build ok, tauri dev clean; Phase 3 ACCEPTED by owner (D-031, 2026-12-29).** Phase 4 (navigation/context/tabs/inspector + sync-state UI + runtime DB/command wiring) IMPLEMENTED + verified 2026-12-29 17:13 per D-032 (cargo 53/53+1 ignored, vitest 38/38, build ok, dev clean); acceptance gate PENDING owner. Phase 5 (filesystem service + FTS5 search + integration port registry/status UI + file-backup queue + client backup boundary) IMPLEMENTED + verified 2026-12-29 17:22 per D-034 (cargo 65/65+1 ignored, vitest 38/38, build ok, dev clean); acceptance gate PENDING owner. Phase 6 VERIFIED 2026-12-29 17:25 (gate tests 5/5, audits clean, `docs/STUDIO-HANDOFF.md` delivered; cargo 70/70+1 ignored, vitest 38/38, build + dev clean) — client milestone Phases 0–6 COMPLETE — Phase 6 ACCEPTED by owner (D-036, 2026-12-29; owner commits personally). Server schema/service deferred to the separately-gated S1–S5 workstream. **S1–S5 CANCELLED by D-038 (2026-12-29) before execution; code reshaping to local-only per docs/RELOCALIZATION-PLAN.md pending owner approval.**

## 17. Proposal and open-question register

Proposals P-01/P-03/P-05 APPROVED (D-014…D-016); P-02/P-04/P-06/P-07/P-09/P-11/P-12 APPROVED (D-027, 15:00); P-10 superseded by D-013 (SQLCipher); P-08 superseded by ADR-001. CR-001 decisions D-017 (engine B), D-018 (offline sync + file backup), D-019 (Linux host), D-020 (Tailscale) CONFIRMED. Action D decisions CONFIRMED: D-021 (pin SQLite ≥ 3.54.0), D-022 (Debian 13 trixie), D-023 (Rust/axum + TCP 8790), D-024 (O-13 backup remainder), D-025 (O-09 key approach), D-026 (LUKS), D-027 (remaining proposals + Phase 2 start), **D-028 (rusqlite version corrected 0.41→0.44.0 for client + server after O-10; libsqlite3-sys 0.41.0 / sqlcipher-src 421 / SQLCipher 4.21.0 / SQLite 3.54.1)**. Remaining OPEN: O-01…O-08 (later phases), O-09 key details (before DB impl), O-11 Linux server build verification (O-10 client VERIFIED 17:28), O-12 install approval. Status in **DECISIONS.md**; coverage in **TRACEABILITY.md**.

## 18. Server host: service, auth, network, security (CR-001) [C: D-017/D-019/D-020] **[SUPERSEDED by D-038 — section preserved as history; §19–§20 likewise superseded]**

- Host: dedicated Lenovo ThinkPad (i5-3230M, 4 GB RAM, 224 GB SSD), Debian 13 trixie minimal [C: D-022; install approval still gated]. Runs ONLY: the OS + security updates, Tailscale, the app API service, and approved backup storage. No general desktop use, no unrelated applications.
- Service: one minimal app-specific authenticated API — Rust + axum (tokio) + rusqlite 0.44.0 `bundled-sqlcipher`, single binary, systemd, non-root service user [C: D-023; rusqlite version corrected 0.41→0.44.0 by D-028]. Binds to the Tailscale interface address only; port TCP 8790 [C: D-023]. No public listener, no port forwarding, no public DNS.
- Auth: per-device bearer tokens issued by an owner-approved procedure; server stores token hashes only; client secret in macOS Keychain [P-09]; least-privilege non-root service user; token rotation/revocation procedure in the runbook.
- Transport: WireGuard end-to-end encryption via Tailscale; optional additional API TLS layer (proposal, not settled).
- Firewall: host firewall default-deny inbound; allow only the tailnet interface + the API port (+ Tailscale's own outbound UDP). Exact rules shown to the owner before any change.
- Data on host: authoritative SQLCipher DB + file-backup copies + DB backups. Host disk encryption (LUKS) APPROVED [C: D-026] for at-rest protection of DB + backup copies; applied at the separately-gated install (exact design shown first).
- Audit/error logging without secrets; no content dumps.
- All machine configuration, installation, credential creation, and network changes require separate explicit owner approval with the exact intended changes shown first (CR-001 §6/§D). Plan approval ≠ operational authorization.

## 19. Sync protocol and version negotiation [C: D-018]

- Operations carry: op id (UUIDv7), entity id, base revision, payload, client timestamp. The server applies atomically, bumps the revision, returns ack + new revision; idempotent replay (op-id dedupe) makes retries safe.
- Pull: client sends its last-synced cursor; server returns changed records since the cursor (including soft-deletes).
- Conflicts: stale base revision → server rejects → client writes both versions to the conflict journal → owner resolves in the UI; no silent last-write-wins.
- Version negotiation: client and server advertise protocol + schema version ranges at handshake; incompatible → explicit "upgrade required" state, never silent data mutation. Server migrations are forward-only with safety copies (§7).
- Cache rebuild: wipe-and-resync recreates the client cache from the server; the outbox must be empty or preserved before rebuild.
- Clock skew: server timestamps are authoritative for ordering; client timestamps informational.

## 20. Host health, monitoring, operations

- Health endpoint (liveness, DB integrity, disk space, backup freshness, schema version), reachable only over the tailnet.
- Service supervision: auto-restart on failure; start on boot; sleep/hibernation disabled for server operation (exact power settings shown for approval before any change).
- Client-side monitoring: sync state, host reachability, last successful sync/backup, pending-op count, conflict count — visible in the UI.
- Runbook (docs/SERVER-OPERATIONS.md): power loss/restart, disk failure, storage full, thermal, OS updates, network change, battery/charger failure; backup retention + restore drills (monthly, DB daily 14 + weekly 8, secondary copy on Mac [C: D-024]); token rotation; incident log without secrets.
- Treat the host as unreliable: every failure mode has documented client behaviour (offline editing continues; outbox durability prevents data loss).