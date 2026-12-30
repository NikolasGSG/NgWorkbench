# NgWorkbench — Phase Sequence (CR-001 revision)

CR-001 artifact · 2026-12-28 · Status: PROPOSED — supersedes the master-instruction phase prompts wherever they assume a local authoritative SQLite. Every owner approval gate is retained; nothing proceeds without explicit owner command. Operational actions (install, configure, credentials, network, machine settings) are separately approval-gated per CR-001 §6/§D — phase approval does not authorize them.

Sources: master instructions (phases 0–6), CR-001 work order A–E, DECISIONS.md D-017…D-020 + ADR-001, ARCHITECTURE.md §§18–20, SERVER-OPERATIONS.md.

## Standing rules (unchanged)

- progress.md at repo root is the source of truth: plan entries BEFORE changes, checkpoints after, never overwrite history, never mark a phase approved on the owner's behalf.
- No commits/pushes/releases without explicit owner approval. No unapproved dependencies/services. No secrets in logs or source control.
- If host/network/credentials are unavailable: implement only approved interfaces and tests with safe local mocks; never invent production settings or claim end-to-end server verification (CR-001 §E).
- Untested compatibility claims are forbidden; documentation facts vs tested facts labelled separately.

## Client workstream (master-instruction phases, revised)

| Phase | Status | Revised content |
|---|---|---|
| 0 | COMPLETE (owner-approved) | Environment inspection, questions, layout decision |
| 1 | COMPLETE | Architecture documents; P-01/P-03/P-05 approved (D-014…D-016); SQLCipher required (D-013); CR-001 revisions (D-017…D-020, ADR-001); remaining proposals P-02/P-04/P-06/P-07/P-09/P-11/P-12 approved (D-027); action D decisions D-021…D-026 registered |
| 2 | **ACCEPTED — owner 2026-12-28 19:15 (D-029)** | Shell + window manager + studio placeholders + core-api skeleton + design tokens. SQLCipher client build verification [O-10 ✓, D-028 rusqlite 0.44.0]. Scaffold committed by owner 73acbb4 |
| 3 | **ACCEPTED — owner 2026-12-29 (D-031)** | Domain entities + artifact graph + **client cache schema** (20 tables) + durable outbox + **sync contracts** (op format, revisions, conflict journal) + versioned migrations + tests (cargo 46/46+1 ignored, vitest 16/16, build ok, dev clean). Server-side schema at S2/S3; local MockHost used. Command IPC wiring + runtime DB init + sync-state UI → Phase 4 |
| 4 | **ACCEPTED — owner 2026-12-29 (D-033)** | Navigation, active-project context, artifact tabs, inspector + runtime DB init + command IPC (22 commands) + window-session persistence per D-032. Tests: cargo 53/53+1 ignored, vitest 38/38, build ok, tauri dev clean + runtime cache init exercised. **[Superseded by D-038: sync-state UI, conflict-review surface, and host-reachability indicator removed in R2a; host-reachability is moot (no host).]** |
| 5 | **ACCEPTED — owner 2026-12-29 (D-035)** | Filesystem service (roots, relocation, on-demand rescan/reconcile, Trash), search (FTS5 bm25), integration ports + status UI, client backup/restore boundary (manual encrypted export/validate/guarded restore). Tests: cargo 65/65+1 ignored, vitest 38/38, build ok, dev clean + live v2→v3 migration. **[Superseded by D-038: file-backup queue and host push removed in R2a; queue is local-only manual export retained.]** |
| 6 | **ACCEPTED — owner 2026-12-29 (D-036). CLIENT MILESTONE (Phases 0–6) COMPLETE** | Verification vs acceptance gates + **outage/sync/version-negotiation/restore-drill gate tests** (5/5, MockHost/offline) + client security review (no listening sockets, secrets/CSP/boundary audits, dependency inventory) + studio handoff guide (`docs/STUDIO-HANDOFF.md`). Cargo 70/70+1 ignored, vitest 38/38, build + dev clean. Owner commits personally. Server-side S1–S5 gates remain separate |

## Server workstream (new — S1…S5) — **CANCELLED by D-038 (2026-12-29) before execution; see docs/RELOCALIZATION-PLAN.md**

Each step: plan entry in progress.md → owner approval → execute → tests/report → checkpoint. Machine actions only after the exact intended changes are shown and approved.

| Step | Content | Gate / dependencies |
|---|---|---|
| S1 | Host baseline: distro CONFIRMED Debian 13 trixie minimal [D-022]. **[CANCELLED by D-038 (2026-12-29) before execution: install plan D-037 superseded; no ThinkPad install, no Tailscale, no API service.]** — `docs/S1-INSTALL-PLAN.md` preserved as history. | No machine actions were taken; S1 install was owner-gated and never executed |
| S2 | Service skeleton: minimal authenticated API — Rust + axum + rusqlite 0.44.0 bundled-sqlcipher, TCP 8790 tailnet-only [D-023; rusqlite version corrected 0.41→0.44.0 by D-028]; per-device token auth (hashes server-side, Keychain client-side), health endpoint, server SQLCipher build verification [O-11], SQLite pin ≥ 3.54.0 [D-021/D-028], supervision/boot-start. Build and test with local mocks first; host deployment only after S1 approval | O-11 build verification; O-09 key details (approach D-025); stack/port confirmed D-023 |
| S3 | Sync implementation: push/pull, base-revision checks, idempotent replay, conflict journal, version negotiation, wipe-and-resync; end-to-end tests against the approved host (or mocks until reachable) | S2 approved; Phase 3 contracts approved |
| S4 | Backup/restore: server DB backups + file-backup intake + retention pruning + restore drills; secondary encrypted copy on the Mac, DB retention daily 14 + weekly 8, monthly drill [D-024] | D-024 resolved (O-13); S3 approved |
| S5 | Hardening + operations: firewall rules applied (exact rules approved), token rotation procedure, runbook completion, failure-scenario drills, monitoring, security review | All prior steps; each machine change separately approved |

## Interleaving and acceptance

- Client phases and server steps interleave only at owner direction; Phase 2 start remains on explicit owner command.
- Acceptance evidence per phase/step: commands + results in progress.md; TRACEABILITY.md rows updated (AR-28…AR-34 for server work).
- Release gates (vision Stage 8) extended: outage behaviour, sync correctness, version negotiation, restore drills, tailnet-only exposure review.
- Open decisions blocking server work: O-12 INSTALL approval (distro confirmed D-022), O-09 key details (approach D-025), O-11 Linux build verification. RESOLVED: service stack + port (D-023), O-13/F6 remainder (D-024), pin (D-021), LUKS (D-026). Client proposals all approved (D-027); Phase 2 in progress.