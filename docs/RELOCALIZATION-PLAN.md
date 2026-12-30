# Relocalization Plan — fully local NgWorkbench (D-038)

Created 2026-12-29 by owner decision. Status: **R2 complete (Option B)** — R2a semantics removal and R2b migration 0004 implemented and verified (suite green). Code reshaping followed this plan; see progress.md for the R2 completion checkpoint.

## 1. Decision

The CR-001 hosted architecture (ADR-001: authoritative DB on a dedicated ThinkPad behind an authenticated API over Tailscale, client cache + durable outbox, conflict journal) is **superseded in full** by owner decision D-038 (2026-12-29). NgWorkbench is henceforth a **fully local, single-machine application on this Mac**: one authoritative SQLCipher database, created/accessed only by the app itself, plus user-owned project folders. No server computer, no Tailscale, no sync protocol, no second key, no remote access in the current product definition (CR-001 Q5 remote-access requirement is explicitly dropped by this decision).

Superseded before execution: D-017, D-018, D-019, D-020, D-022, D-023 (server parts), D-024 (server-backup parts), D-026, D-037 (S1 install approval). Unaffected and retained: D-013 SQLCipher at rest, D-021/D-028 SQLite ≥3.54.0 pin (rusqlite 0.44.0 bundled-sqlcipher), D-030 client key procedure (it becomes *the* key procedure), all client-milestone decisions (Phases 0–6 D-001…D-036 except as noted).

**Assumption to confirm at R2 approval:** the S1 ThinkPad install was **not** executed (approved 17:34, superseded 17:43, before any execution report). If it was executed, disposition of that machine is a separate owner decision; this plan never touches it.

## 2. Codebase analysis (verified by grep, 2026-12-29)

Good news: **no server or network code exists.** There is no axum, no Tailscale code, no sockets (`TcpListener` grep clean), and no server dependencies in Cargo.toml/package.json. Everything server-related is client-side contracts exercised against an in-memory MockHost. The coupling surface is therefore contained:

| Subsystem | Files | Coupling | Local-only disposition |
|---|---|---|---|
| Sync contracts | `src-tauri/src/core/sync.rs` (Op, HostApi, MockHost, outbox, conflict journal, cursor, handshake, `PROTOCOL_VERSION`) | Whole module exists only for host sync | Remove (stage R2) |
| Mutation enqueue | `repositories.rs` (9 `sync::enqueue` sites), `graph.rs::create_link` (1) | Every local write inserts an outbox row in the same tx | Stop enqueueing; writes become plain local transactions |
| Sync commands | `commands/mod.rs`: `sync_status`, `list_conflicts`; `DbState.restore_from_backup` + `core/backup.rs::ensure_restore_allowed` guard on `pending_count` | UI + restore guard depend on outbox | Remove commands; restore guard becomes confirm-only (no pending state exists locally) |
| Schema | Migration 0001: `outbox`, `conflict_journal`, `sync_cursor` tables; per-entity `revision` columns; migration 0003: `file_backup_queue` | Tables live in every existing DB | Migration 0004 drops the four tables (safety copy first, per existing machinery). `revision` columns **kept** (harmless local mutation counters; future undo may use them) |
| App info | `app_info` reports `protocol_version` | Version negotiation artefact | Report schema version only |
| Frontend sync| `core-api/sync-state.ts` (+test), `SyncIndicator.tsx`, `ConflictReview.tsx`, context `syncStatus/refreshSync`, `types.ts` (SyncStatus/ConflictRecord/Op/Handshake), Sidebar sync section, Operate placeholder text, `queue_file_backup` UI in ArtifactSurface | Host-shaped UI | Remove indicator/conflict UI + queue button; Operate placeholder reworded |
| Tests | `tests/sync.rs` (7), outbox assertions in `repositories.rs`/`phase5.rs`/`workspace.rs`, gate scenarios in `phase6_gates.rs` (outage/resync/version/restore-drill) | Test suite encodes hosted model | Rewrite/remove per stage; offline-durability + export/restore + secrecy gates carry over in local form |
| Keys | `core/keys.rs` (Keychain client half used; server-file half only in comments) | Two-key model in comments/docs only | Client Keychain key becomes the sole DB key; comments/docs updated. No code-path change needed for the key itself |
| Untouched | domain, graph queries, search (FTS5), files scan/relocate/import/trash, window sessions/tabs/palette, persistence/migration machinery, backup export/validate mechanics | — | No change |

Existing data continuity: the current cache DB file (app-data dir, Keychain key) **becomes** the authoritative store with no conversion — same file, same key, same schema minus dropped tables at migration 0004. Project folders are untouched throughout.

## 3. Target local architecture

- One SQLCipher DB (existing `ngworkbench-cache.db`, WAL, single writer in the Rust core), Keychain-held 32-byte key (D-030), encrypted backups via the existing manual export (checkpoint+copy) to owner-chosen paths. Recommend (owner habit, not code): keep periodic exports on an external drive — the single-machine loss risk D-038 accepts should be mitigated by export discipline.
- Mutations = local transactions (validation → service → repository → commit → `workspace-changed` broadcast). No outbox, no revisions handshake, no conflict journal: there is no second writer to conflict with.
- Files stay authoritative in user folders (relative refs, Trash-only delete) exactly as built in Phase 5, minus the host-bound backup queue.
- Window/search/graph/inspector behaviour unchanged. Sync indicator replaced by nothing (or, if desired, a static “Stored on this Mac” label — cosmetic choice at R2).

## 4. Options considered

- **A. Dormancy:** hide sync UI/commands, keep tables + enqueue running. Lowest risk, reversible — but dead headed code, pointless outbox writes on every mutation, and permanent doc/code mismatch. Rejected as the end state (acceptable only as a transient stage).
- **B. Clean staged removal (RECOMMENDED):** R2a — remove sync semantics (stop enqueueing, delete sync module/UI/commands/tests for sync, simplify restore guard, rewrite affected tests); R2b — migration 0004 drops `outbox`/`conflict_journal`/`sync_cursor`/`file_backup_queue`, bump schema to v4, add migration-from-v3 test (data preserved, safety copy verified). Two verifiable sub-steps, each leaving a green suite.
- **C. Repurpose outbox as local journal** for a future undo feature (O-04 full journal was deferred). Attractive long-term, but designing undo semantics now would be scope invention; the `revision` columns stay, so C remains available later without keeping Op machinery today. Deferred, not chosen.

## 5. Risks / trade-offs (owner-accepted by D-038)

- Remote/multi-device access no longer exists; re-adding sync later means re-adding a protocol (revision columns retained ease this).
- Single-machine failure domain: mitigate via export discipline (external encrypted copies). Optional future improvement: scheduled export prompt — not in R2 scope.
- Migration 0004 is destructive to the four dropped tables only; existing safety-copy-before-migration machinery applies, and their contents are by construction empty of unsynced value in the local model (outbox rows were never pushed anywhere real).

## 6. Verification per stage (R2, when approved)

cargo test (target: former sync tests replaced by local-model equivalents; migration-from-v3, restore-without-pending-guard, offline durability retained in local form) → vitest (sync-state suite removed/replaced) → build → tauri dev smoke + visual check (no sync indicator/conflict UI; backup section intact) → checkpoint + TRACEABILITY (AR-07/10/15/27/28–34 final local statuses).

## 7. Decision points at R2 approval

1. Confirm Option B staged (recommended) vs A dormancy.
2. Confirm S1 was not executed (or state ThinkPad disposition separately).
3. Confirm backup posture: manual exports only (current) vs adding an export reminder/schedule later.
