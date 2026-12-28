# NgWorkbench — Decision Register

Phase 1 artifact · 2026-12-28 · Companion to ARCHITECTURE.md and progress.md.
Statuses: **CONFIRMED** (owner-approved, with source) · **PROPOSED** (awaiting owner approval — not settled) · **OPEN** (deferred; needs owner decision before the listed phase).

## Confirmed decisions

| ID | Date | Decision | Source |
|---|---|---|---|
| D-001 | 2026-12-28 | Official product name: **NgWorkbench** (exact casing). Applies to app name, identifiers, bundle id, window titles, DB metadata, docs. Supersedes NGSGprojectPad/GSGprojectPad. | Owner decision; development_plan.md line 933 |
| D-002 | 2026-12-28 | Baseline: Tauri 2, React, TypeScript, SQLite; Intel x86_64; macOS 13.0 minimum; English UI; single user; local-first/offline. Unchanged unless owner explicitly changes. | Master instructions; vision plan |
| D-003 | 2026-12-28 | Milestone scope: shared core workspace platform only, phases 0–6. No specialist studio features; no browser engine choice; no Spotify connection; no VS Code embedding; ports/interfaces only. | Master instructions |
| D-004 | 2026-12-28 | Layout: repo root = /Users/niko/Desktop/NGSGprojectPad (outer folder); app code in NgWorkbench/ subfolder; docs in outer docs/. git initialized on `main`; no commits/pushes/releases without explicit owner approval. Root interpretation flagged to owner for correction. | Owner answers Q1/Q6 |
| D-005 | 2026-12-28 | **Multi-window support is required** (single-window recommendation rejected). Detailed model = proposal P-01. | Owner answer Q2 |
| D-006 | 2026-12-28 | Studio split: Plan, Create (docs/slides/sheets/canvas), Research knowledge = native in-app modules (later roadmaps); Build code editing = VS Code integration; browser + Spotify = typed integration ports only, models undecided. | Owner answer Q3 |
| D-007 | 2026-12-28 | Toolchain: Vite + React 19 + TypeScript 5.x; npm; plain CSS custom properties (no UI framework); rusqlite with bundled SQLite; versioned SQL migrations via PRAGMA user_version; Vitest + cargo test. | Owner answer Q4 |
| D-008 | 2026-12-28 | DB and app data in ~/Library/Application Support/NgWorkbench/ (outside synced folders); project folders user-chosen; backup export destination decided later. | Owner answer Q5 |
| D-009 | 2026-12-28 | Documentation location: /Users/niko/Desktop/NGSGprojectPad/docs/ (ARCHITECTURE.md, DECISIONS.md, TRACEABILITY.md). | Owner answer Q6 |
| D-010 | 2026-12-28 | Accepted limitation: develop/test on macOS 13.7.8 Intel; deployment target 13.0; no claim of verified behaviour on 13.0 itself. | Owner answer Q7 |
| D-011 | 2026-12-28 | Standing file/data rules: user-owned ordinary project folders; relative paths under one project root; relocation via one root-path update; SQLite = metadata/links only, never sole copy of authored content; Trash-only file deletion, never permanent erase; estimates/actual time/dependencies stored from day one; offline core; no cloud/telemetry/accounts/paid deps/AI without asking. | Vision plan; master instructions |
| D-012 | 2026-12-28 | Phase 0 approved; Phase 1 (architecture documents only, no code) authorized. | Owner decision: "Approved, you may begin phase 1" |
| D-013 | 2026-12-28 | **Encryption at rest required: SQLCipher** for the core database (owner override of P-10's no-encryption proposal). Stack unchanged — SQLCipher is encrypted SQLite. Key management = O-09; build feasibility verification = O-10. Backups are encrypted copies; restore requires the same key. | Owner decision: "i want sqlcipher" |
| D-014 | 2026-12-28 | P-01 multi-window model APPROVED as proposed (per-window workspace context, shared data + event broadcast, session restore, tab/open-in-new-window behaviour). | Owner decision: "p-01 approved" |
| D-015 | 2026-12-28 | P-03 file-backed notes APPROVED as proposed (Markdown files in project folder; DB holds metadata + relative path). | Owner decision: "p-03 approved" |
| D-016 | 2026-12-28 | P-05 artifact graph APPROVED as proposed (single typed edge table artifact_link with backlinks and broken-target detection). | Owner decision: "p-05 approved" |

## Proposals awaiting owner approval (not settled)

| ID | Proposal | Why it matters | Final decision point |
|---|---|---|---|
| P-01 | **APPROVED → D-014.** Multi-window model: N full-workspace windows, independent per-window context (active project/tabs/inspector), shared data; single SQLite writer + event broadcast keeps windows consistent; per-window session persisted and restored; open artifact = tab in current window, explicit "Open in new window", focus existing tab if already open; last-window-close quits. | Defines shell, state, and consistency architecture (D-005 requires multi-window but not the model). | Phase 1 approval; restoration/shortcut details Phase 4 |
| P-02 | Code organization: single Rust crate with layered modules (commands → services → repositories; pure domain); frontend folders shell/workspace/studios/core-api/design; studio manifest registration; no studio→studio imports. | Module boundaries and testability; future studios plug in without core changes. | Phase 1 approval; scaffolded Phase 2 |
| P-03 | **APPROVED → D-015.** Notes are file-backed: Markdown files in the project folder; DB stores metadata + relative path. Same rule later for documents/slides/spreadsheets in documented formats. | Implements "DB never the only copy" for notes; keeps files usable in Finder. | Phase 1 approval; schema Phase 3 |
| P-04 | Data naming: UUIDv7 TEXT primary keys; INTEGER unix-millisecond UTC timestamps; DB file name ngworkbench.db. | Stable ids, ordering, portability; avoids autoincrement collisions across future sync/import. | Phase 1 direction; finalized Phase 3 |
| P-05 | **APPROVED → D-016.** Artifact graph = one typed edge table artifact_link(source, target, relation) for all cross-item links, with backlinks and broken-target detection (vs per-type join tables). | Extensibility for future studio artifacts without schema churn. | Phase 1 direction; finalized Phase 3 |
| P-06 | Search = SQLite FTS5 over projects/tasks/notes/file names; incremental index on mutations; rebuild command; future studios expose indexable text. | Search contract and dependency-free implementation (bundled SQLite). | Phase 1 direction; rules Phase 5 |
| P-07 | Settings = key/value table in the DB (theme, motion, workspace defaults); no scattered config files. | Single source of truth; backup covers preferences. | Phase 1 approval |
| P-08 | Concurrency: WAL mode, foreign_keys ON, single writer connection in persistence service; committed mutations broadcast events to all windows. | Multi-window consistency and crash safety. | Phase 1 approval |
| P-09 | Future integration secrets (e.g., Spotify tokens) stored in macOS Keychain; never in DB, logs, or progress.md. | Security boundary before any integration exists. | Phase 1 approval |
| P-10 | **SUPERSEDED → D-013: owner requires SQLCipher encryption at rest.** Original proposal was no encryption for the core DB. | Affects dependency set, performance, backup/restore design. | Resolved 2026-12-28 |
| P-11 | Typed error taxonomy across IPC (Validation, NotFound, Conflict, PermissionDenied, Io, Db, Migration, IntegrationUnavailable, Cancelled) + port status model (unavailable/disconnected/connected/error). | Consistent error/recovery UX and testable integration boundaries. | Phase 1 approval |
| P-12 | Soft delete via deleted_at on deletable records; trash views; physical files → macOS Trash only; purge/retention values undecided. | Recovery guarantees without permanent data loss. | Phase 1 direction; retention Phase 5 |

## Open items (deferred — owner decision required before the listed phase)

| ID | Open item | Needed by |
|---|---|---|
| O-01 | Backup schedule, retention, default location; restore validation details | Phase 5 |
| O-02 | Workspace layout details: tab behaviour, keyboard shortcut map, window-session restoration rules, multi-window edge cases | Phase 4 |
| O-03 | File rules: watcher handling of moved/renamed/missing/duplicate files; import collision rules | Phases 4/5 |
| O-04 | Undo scope/duration; trash retention/purge policy | Phase 5 |
| O-05 | Browser engine, profile/session isolation, permissions, downloads; feasibility vs Ventura WKWebView (may impact baseline — ask first) | Later integration roadmap |
| O-06 | Spotify experience model (control surface, account connection, offline behaviour); policy/eligibility verification | Later integration roadmap |
| O-07 | VS Code window/bridge model (coordinated window vs extension context exchange) | Later integration roadmap |
| O-08 | Search ranking/inclusion rules | Phase 5 |
| O-09 | SQLCipher key management: storage location (Keychain proposed, cf. P-09), generation/derivation (raw key vs passphrase), rotation, key-loss behaviour (DB unrecoverable — explicit user warning required), backup/restore key handling | Phases 2/3, before DB implementation |
| O-10 | SQLCipher build verification: rusqlite bundled-sqlcipher with FTS5 on Ventura CLT (CommonCrypto vs OpenSSL backend), no Homebrew dependency; performance baseline on the target Intel hardware | Phase 2 dependency approval |

Vision-plan owner decisions not settled by the master instructions (mandatory file formats and fidelity, scale targets, external/paid-service policy, studio delivery order, exclusions, portability guarantees) remain OPEN in development_plan.md and are required before the corresponding studio roadmaps — not blockers for this architecture milestone.

## Change rule

Append new entries; never rewrite history. A proposal becomes CONFIRMED only with an explicit owner answer recorded here and in progress.md (source + date).