# NgWorkbench — Requirements Traceability Matrix (core workspace milestone)

Phase 1 artifact · 2026-12-28 · Skeleton — rows are completed as phases deliver evidence.
Sources: MI = master instructions (phase prompts/gates); VP = development_plan.md (vision); Qn = owner answers 2026-12-28; D/P/O = DECISIONS.md ids.
Status values: planned · in progress · ready for review · approved · deferred · blocked. Nothing is marked approved without an explicit owner acceptance recorded in progress.md.

## Core milestone requirements

| ID | Requirement | Source | Component(s) | Phase | Test / evidence planned | Status |
|---|---|---|---|---|---|---|
| AR-01 | One workspace hosting six studios via registered modules; shell starts in confirmed environment | MI P2; VP workspace | shell, studio manifests | 2 | shell launch on 13.7.8 Intel; nav smoke tests | planned |
| AR-02 | Multi-window support with shared data and per-window context | Q2 (D-005); P-01 | window manager, workspace session | 2, 4 | multi-window open/close; cross-window mutation refresh | planned (model pending approval) |
| AR-03 | Active-project context preserved across navigation/studios | MI P4; VP | workspace context | 4 | switching tests; context after restart | planned |
| AR-04 | Shared artifact graph: links among items, backlinks, broken-link states | MI P3; VP artifact graph | graph service | 3, 4 | relationship integrity; broken-target tests | planned (D-016 approved) |
| AR-05 | User-owned folders; relative refs; relocation via one root update | VP file rules; MI P5 (D-011) | filesystem service | 5 | relocation test; missing/moved file tests | planned |
| AR-06 | DB never the sole copy of authored content; notes file-backed | D-011; P-03 | persistence, files | 3 | note file exists in project folder; DB holds metadata only | planned |
| AR-07 | DB outside synced folders (app support dir) | Q5 (D-008) | persistence | 2, 3 | path assertion test | planned |
| AR-08 | Trash-only file deletion; soft-deleted records recoverable | D-011; P-12 | files, persistence | 3, 5 | delete→trash tests; no permanent-erase path exists | planned |
| AR-09 | Estimates, actual time, dependencies stored from first schema | VP; MI P3 (D-011) | domain schema | 3 | schema/migration tests incl. dependency rows | planned |
| AR-10 | Offline core: all shared functions work without network | MI; VP (D-002) | all core services | 2–6 | offline test pass (network disabled) | planned |
| AR-11 | Typed integration ports (browser/Spotify/VS Code): status, permissions, errors, timeouts, unavailable behaviour; no implementations/connections | MI P5; D-003 | ports registry | 5 | disconnected-integration tests; core unaffected | planned |
| AR-12 | Backup/restore boundary: dated backups, validation, confirmed restore, export | MI P5; VP safety | backup service | 5 | backup/restore round-trip; no silent replacement | planned (O-01) |
| AR-13 | Undo boundary (scope/duration owner-approved) | MI P5; VP safety | undo journal | 5 | undo recovery tests | planned (O-04) |
| AR-14 | Global search across projects/tasks/notes/file names | MI P5; VP | search service | 5 | search tests across record types | planned (P-06, O-08) |
| AR-15 | Versioned migrations; tests for creation/update/integrity/restart/migration; no destructive migration | MI P3; D-007 | persistence | 3 | migration-from-v1 tests; restart persistence | planned |
| AR-16 | Module boundaries visible in code; single typed IPC door; no studio→studio coupling | MI P2/P6 | commands, core-api, studios | 2, 6 | dependency-rule review; boundary tests | planned (P-02) |
| AR-17 | Navigation, tabs/work surfaces, inspector, recent/open items, command entry | MI P4; VP components | shell, workspace | 4 | navigation/reopen tests; state after restart | planned (O-02) |
| AR-18 | Unsaved/loading/error/recovery states visible; typed errors | MI P4; P-11 | shell, core-api | 4 | state tests; error-path tests | planned |
| AR-19 | Field-station design system applied where settled (tokens, ruled rows, status shape+text, motion rules) | VP design guide; session instructions | design system | 2, 4 | visual review; contrast checks | planned (O-02) |
| AR-20 | Keyboard access, accessibility, reduce-motion support | MI P6; VP | shell, design | 4, 6 | accessibility checks; reduce-motion test | planned |
| AR-21 | Initial threat/privacy review | MI P1 | docs/ARCHITECTURE.md §14 | 1 | review recorded | ready for review |
| AR-22 | Requirements→component→test matrix + studio handoff guide | MI P6 | docs/TRACEABILITY.md, handoff | 1 (skeleton), 6 | matrix completeness review | in progress |
| AR-23 | Performance targets + instrumentation (startup, search, large projects, autosave, recovery) | MI P6; VP release bar | core services | 6 | measurements vs owner-set targets | planned (targets OPEN) |
| AR-24 | No unapproved dependencies/services; dependency inventory; secrets never logged | MI rules; P-09 | dependency register | all | inventory review each phase | in progress |
| AR-25 | progress.md audit trail: plans before changes, checkpoints after blocks, phase approvals recorded | MI progress control | progress.md | all | log review at each gate | in progress |
| AR-26 | Documented dev/test commands; builds/tests run where environment supports; skipped checks recorded | MI P2/P6 | docs, CI-less local commands | 2, 6 | command output evidence in progress.md | planned |
| AR-27 | Encryption at rest via SQLCipher; key management; encrypted backup/restore | Owner 2026-12-28 (D-013) | persistence, backup, Keychain boundary | 2, 3, 5 | DB encrypted at rest; wrong-key failure; backup/restore with key; build verification | planned (O-09, O-10) |

## Deferred (not this milestone — registered for traceability)

| Group | Source | Disposition |
|---|---|---|
| Specialist studio features (catalogue items 1–232 beyond shared platform): editors, slides, spreadsheets, canvas, browser behaviour, Spotify playback, VS Code handoff implementation, meetings, automation, AI, sync/collaboration | VP catalogue; MI scope rule | DEFERRED to owner-approved studio roadmaps; each needs its own parity matrix, formats, tests before implementation |
| Plan-studio full Asana-class parity (VP Stage 1) | VP delivery sequence | DEFERRED — follows this architecture milestone per owner roadmap |
| Vision-plan open decisions (formats/fidelity, scale, services policy, studio order, exclusions, portability) | VP decisions list | OPEN — required before corresponding roadmaps |

## Update rule

Each phase checkpoint updates the affected rows with implementation paths and test evidence (commands + results in progress.md). Deferred rows are never marked complete. Owner approvals are recorded with date and source.