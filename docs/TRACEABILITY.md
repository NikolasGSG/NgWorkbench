# NgWorkbench — Requirements Traceability Matrix (core workspace milestone)

Phase 1 artifact · 2026-12-28 · Skeleton — rows are completed as phases deliver evidence. CR-001 client/server rows added 2026-12-28 14:32 (AR-28…AR-34; AR-07/10/12/15/27 revised).
Sources: MI = master instructions (phase prompts/gates); VP = development_plan.md (vision); CR-001 = authoritative-host change request 2026-12-28; Qn = owner answers 2026-12-28; D/P/O = DECISIONS.md ids; S1–S5 = server workstream phases (PHASE-SEQUENCE.md).
Status values: planned · in progress · ready for review · approved · deferred · blocked. Nothing is marked approved without an explicit owner acceptance recorded in progress.md.

## Core milestone requirements

| ID | Requirement | Source | Component(s) | Phase | Test / evidence planned | Status |
|---|---|---|---|---|---|---|
| AR-01 | One workspace hosting six studios via registered modules; shell starts in confirmed environment | MI P2; VP workspace | shell, studio manifests | 2 | shell launch on 13.7.8 Intel; nav smoke tests | in progress (scaffold built; tauri dev launched without error 17:28; visual nav smoke pending — not inspectable headlessly) |
| AR-02 | Multi-window support with shared data and per-window context | Q2 (D-005); P-01 | window manager, workspace session | 2, 4 | multi-window open/close; cross-window mutation refresh | planned (model approved D-014) |
| AR-03 | Active-project context preserved across navigation/studios | MI P4; VP | workspace context | 4 | switching tests; context after restart | planned |
| AR-04 | Shared artifact graph: links among items, backlinks, broken-link states | MI P3; VP artifact graph | graph service | 3, 4 | relationship integrity; broken-target tests | planned (D-016 approved) |
| AR-05 | User-owned folders; relative refs; relocation via one root update | VP file rules; MI P5 (D-011) | filesystem service | 5 | relocation test; missing/moved file tests | planned |
| AR-06 | DB never the sole copy of authored content; notes file-backed | D-011; P-03 | persistence, files | 3 | note file exists in project folder; DB holds metadata only | planned |
| AR-07 | Authoritative DB on host only; client cache outside synced folders (app support dir); clients never open the authoritative file | Q5 (D-008 re-scoped); CR-001 (D-017) | persistence, host API | 2, 3, S2–S3 | path assertion test; no client code path opens the server DB | planned |
| AR-08 | Trash-only file deletion; soft-deleted records recoverable | D-011; P-12 | files, persistence | 3, 5 | delete→trash tests; no permanent-erase path exists | planned |
| AR-09 | Estimates, actual time, dependencies stored from first schema | VP; MI P3 (D-011) | domain schema | 3 | schema/migration tests incl. dependency rows | planned |
| AR-10 | Offline core: all shared functions work without network via cache + durable outbox; sync state visible; reconnect push-then-pull; conflicts journaled | MI; VP; CR-001 (D-002 partially superseded, D-018) | all core services, sync engine | 2–6, S3 | offline test pass (network disabled); outage/reconnect tests; conflict-journal tests | planned |
| AR-11 | Typed integration ports (browser/Spotify/VS Code): status, permissions, errors, timeouts, unavailable behaviour; no implementations/connections | MI P5; D-003 | ports registry | 5 | disconnected-integration tests; core unaffected | planned |
| AR-12 | Backup/restore boundary: server DB backups (dated, encrypted, validated, confirmed restore), file backups client→host (daily 14 + weekly 8), cache rebuild, export | MI P5; VP safety; CR-001 (D-018) | backup service, host API | 5, S4 | backup/restore round-trip; no silent replacement; restore drill | planned (O-13 resolved D-024) |
| AR-13 | Undo boundary (scope/duration owner-approved) | MI P5; VP safety | undo journal | 5 | undo recovery tests | planned (O-04) |
| AR-14 | Global search across projects/tasks/notes/file names | MI P5; VP | search service | 5 | search tests across record types | planned (P-06 approved D-027, O-08) |
| AR-15 | Versioned migrations on BOTH stores; server-side migrations; version negotiation; tests for creation/update/integrity/restart/migration; no destructive migration | MI P3; D-007; CR-001 (D-017) | persistence, host API, sync engine | 3, S2–S3 | migration-from-v1 tests; restart persistence; incompatible-version handshake test | planned |
| AR-16 | Module boundaries visible in code; single typed IPC door; no studio→studio coupling | MI P2/P6 | commands, core-api, studios | 2, 6 | dependency-rule review; boundary tests | in progress (P-02 approved D-027; layered commands→core boundaries + single IPC door scaffolded Phase 2; dependency-rule review pending) |
| AR-17 | Navigation, tabs/work surfaces, inspector, recent/open items, command entry | MI P4; VP components | shell, workspace | 4 | navigation/reopen tests; state after restart | planned (O-02) |
| AR-18 | Unsaved/loading/error/recovery states visible; typed errors | MI P4; P-11 | shell, core-api | 4 | state tests; error-path tests | planned |
| AR-19 | Field-station design system applied where settled (tokens, ruled rows, status shape+text, motion rules) | VP design guide; session instructions | design system | 2, 4 | visual review; contrast checks | planned (O-02) |
| AR-20 | Keyboard access, accessibility, reduce-motion support | MI P6; VP | shell, design | 4, 6 | accessibility checks; reduce-motion test | planned |
| AR-21 | Initial threat/privacy review | MI P1 | docs/ARCHITECTURE.md §14 | 1 | review recorded | ready for review |
| AR-22 | Requirements→component→test matrix + studio handoff guide | MI P6 | docs/TRACEABILITY.md, handoff | 1 (skeleton), 6 | matrix completeness review | in progress |
| AR-23 | Performance targets + instrumentation (startup, search, large projects, autosave, recovery) | MI P6; VP release bar | core services | 6 | measurements vs owner-set targets | planned (targets OPEN) |
| AR-24 | No unapproved dependencies/services; dependency inventory; secrets never logged | MI rules; P-09 | dependency register | all | inventory review each phase | in progress |
| AR-25 | progress.md audit trail: plans before changes, checkpoints after blocks, phase approvals recorded | MI progress control | progress.md | all | log review at each gate | in progress |
| AR-26 | Documented dev/test commands; builds/tests run where environment supports; skipped checks recorded | MI P2/P6 | docs, CI-less local commands | 2, 6 | command output evidence in progress.md | in progress (README dev/test commands documented; vitest 10/10, cargo test 8/8, tsc+vite build, tauri dev launch evidence recorded 17:28) |
| AR-27 | Encryption at rest via SQLCipher on BOTH stores; two-key management; encrypted backup/restore | Owner 2026-12-28 (D-013 re-scoped, ADR-001) | persistence, host store, backup, Keychain boundary | 2, 3, 5, S2 | both stores encrypted at rest; wrong-key failure; backup/restore with key; client + server build verification | planned (pin D-021/D-028; O-09 approach D-025, details open; **O-10 client VERIFIED 17:28** — runtime SQLite 3.54.1 / SQLCipher 4.21.0 community, FTS5, encrypt + wrong-key rejection, CommonCrypto backend; O-11 Linux server build open) |
| AR-28 | Server API service + authentication: minimal authenticated app API; per-device tokens (server hashes only, client Keychain); least-privilege service user; atomic applies | CR-001 §1/§4 (D-017) | host API service | S2–S3 | auth rejection tests; token rotation; atomic-apply tests (safe local mocks until host approved) | planned (stack/port confirmed D-023; rusqlite 0.44.0 D-028) |
| AR-29 | Network/transport security: tailnet-only bind; default-deny firewall; no public ports/listeners/DNS; WireGuard E2E encryption | CR-001 §5 (D-020) | host config, Tailscale | S1–S2, S5 | bind-address assertion; firewall rule review (exact rules shown before change); exposure check | planned (O-12; ops gated) |
| AR-30 | Sync + conflict journal: ordered push, base-revision check, idempotent replay, pull cursor, stale-op rejection → both versions kept for owner review | CR-001 §7 (D-018) | sync engine, host API | 3 (contracts), S3 | sync round-trip; retry/idempotency; conflict-journal tests; wipe-and-resync | planned |
| AR-31 | File backup separate from records: working copies local; DB metadata/relative refs/hashes; Mac→host push when reachable; confirmed restore; retention daily keep 14 + weekly keep 8 | CR-001 §8 (D-018) | filesystem, backup service, host API | 5, S4 | file-backup round-trip; restore confirmation; retention pruning test | planned |
| AR-32 | Host health/monitoring/runbook: health endpoint (liveness/integrity/disk/backup freshness/schema version); auto-restart; boot start; failure scenarios documented; client monitoring UI | CR-001 §6 (D-017/D-019) | host service, sync UI, SERVER-OPERATIONS.md | S2, S5 | health-endpoint tests; outage behaviour tests; runbook review | planned (power settings gated) |
| AR-33 | Version negotiation: protocol + schema version handshake; incompatible → explicit upgrade-required state; never silent mutation | CR-001 §C (D-017/D-018) | sync engine, host API | S3 | handshake compatibility matrix tests | planned |
| AR-34 | Linux host baseline + minimal service inventory: supported distro; ONLY OS updates, Tailscale, API service, approved backups; no unrelated apps | CR-001 §3 (D-019) | host config, SERVER-OPERATIONS.md | S1 | distro support evidence (official docs); service inventory review | planned (distro confirmed D-022; install gated) |

## Deferred (not this milestone — registered for traceability)

| Group | Source | Disposition |
|---|---|---|
| Specialist studio features (catalogue items 1–232 beyond shared platform): editors, slides, spreadsheets, canvas, browser behaviour, Spotify playback, VS Code handoff implementation, meetings, automation, AI, multi-user collaboration | VP catalogue; MI scope rule | DEFERRED to owner-approved studio roadmaps; each needs its own parity matrix, formats, tests before implementation. Single-user offline sync with the host is IN scope (CR-001, AR-30) |
| Plan-studio full Asana-class parity (VP Stage 1) | VP delivery sequence | DEFERRED — follows this architecture milestone per owner roadmap |
| Vision-plan open decisions (formats/fidelity, scale, services policy, studio order, exclusions, portability) | VP decisions list | OPEN — required before corresponding roadmaps |

## Update rule

Each phase checkpoint updates the affected rows with implementation paths and test evidence (commands + results in progress.md). Deferred rows are never marked complete. Owner approvals are recorded with date and source.