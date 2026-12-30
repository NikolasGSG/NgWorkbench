# NgWorkbench — Server Operations Runbook (Linux host)

CR-001 artifact · 2026-12-28 · Status: **SUPERSEDED/RETIRED by D-038 (2026-12-29)** — the hosted model is abandoned before execution; no machine action was ever taken under this runbook. Preserved as history; the app is now fully local (see docs/RELOCALIZATION-PLAN.md). Every operational step below requires separate explicit owner approval with the exact intended changes shown first (CR-001 §6/§D). Plan approval ≠ operational authorization. No credentials, tokens, or private network details are recorded here or in source control.

Companion documents: ARCHITECTURE.md §§18–20 (service/auth/network/health contracts), DECISIONS.md D-017…D-020 + ADR-001, PHASE-SEQUENCE.md (server workstream S1–S5).

## 1. Host inventory (owner-confirmed facts)

| Item | Value | Source |
|---|---|---|
| Machine | Lenovo ThinkPad (dedicated; sole purpose = this app's data service) | Owner Q1/Q3 |
| CPU | Intel Core i5-3230M @ 2.60 GHz (3rd-gen Ivy Bridge, 2C/4T) | Owner Q1 |
| RAM | 4 GB | Owner Q1 |
| GPU | Intel HD 4000 (irrelevant to headless service; no desktop use) | Owner Q1 |
| Storage | 224 GB SSD | Owner Q1/F2 |
| Current OS | Windows 10 22H2 — TO BE REPLACED with supported Linux [D-019] | Owner F1/F4=c |
| Data to preserve | None — install may wipe the laptop | Owner F3 |
| Users/devices | 1 user, 1 client device (Ventura Intel Mac); remote access needed | Owner Q4/Q5/Q11 |
| Network | No DHCP reservation; no restrictions; Tailscale overlay approved [D-020] | Owner Q9/F5 |
| Maintainer | Owner | Owner F6 |
| Distro | Debian 13 "trixie" minimal CONFIRMED [D-022] — amd64 baseline x86-64 (v1) supports i5-3230M; stable 13.8, full support EOL 2028-08-09, LTS 2030-06-30. **Install approval still separate** | Owner 15:00 "3 - confirmed"; debian.org/releases |

## 2. Minimal service inventory (approved scope only)

The host runs ONLY:
1. Supported Linux OS + its security/maintenance updates [D-019; distro O-12].
2. Tailscale node (WireGuard mesh; coordination account) [D-020].
3. The app API service (Rust + axum + rusqlite 0.44.0 bundled-sqlcipher [D-023; rusqlite version corrected 0.41→0.44.0 by D-028]; authenticated; binds tailnet address only; port TCP 8790 [D-023]) [D-017].
4. Approved backup storage: file-backup copies + DB backups [D-018; retention/secondary destination O-13].

Optional, only if separately approved: tailnet-only SSH for maintenance. NO general desktop use, NO unrelated applications, NO public listeners/ports/DNS, NO remote-access software beyond Tailscale.

Service account: dedicated non-root user, least privilege; owns only the DB, backup store, and service files. Exact user/group/permission layout shown for approval before creation.

## 3. Health checks and monitoring

- Health endpoint (tailnet-only): liveness, DB integrity check, free disk space, backup freshness, schema/protocol version. Exact checks defined with the service proposal (S2).
- Service supervision: auto-restart on failure; start on boot (mechanism per distro, shown for approval).
- Power: sleep/hibernation disabled for server operation; lid-close behaviour set to ignore. EXACT power settings shown to owner before any change (CR-001 §6).
- Client-side monitoring (in app UI): sync state, host reachability, last successful sync/backup, pending-op count, conflict count.
- Log review cadence and alert thresholds: proposed with S2/S5; no secrets in logs.

## 4. Backup and restore

- DB backups: SQLite online-backup API on the host → dated encrypted (SQLCipher) copies; validate via integrity check; restore only with explicit owner confirmation + pre-restore safety copy; never silent replacement. **[CORRECTION flagged Phase 3, 2026-12-29: the online-backup API refuses SQLCipher-encrypted DBs (bypasses the codec). Use a SQLCipher-compatible method — VACUUM INTO / sqlcipher_export / WAL-checkpoint + encrypted file copy (client safety copies already use checkpoint+copy, verified). Server backup mechanism finalized at S4.]**
- File backups: client pushes changed authored files via authenticated API when reachable; dated copies on host; retention daily keep 14 + weekly keep 8 [C: D-018]. Restore host→client only with explicit confirmation.
- CONFIRMED [D-024, O-13 resolved]: secondary encrypted DB-backup copy on the client Mac; DB backup retention daily keep 14 + weekly keep 8; monthly restore drill.
- Single-machine risk: authoritative DB and its primary backups live on the SAME laptop. Mitigated by the secondary encrypted copy on the Mac [D-024]; residual risk if both machines are lost simultaneously (reported; owner-aware).
- Key handling: server DB key and client cache key are separate [D-025 approach: server 0600 service-owned key file + LUKS; client Keychain]; generation/rotation/loss-warning/backup-key procedure finalized before DB implementation [O-09]. Key-loss makes a store unrecoverable — explicit warning required.

## 5. Failure scenarios (client behaviour is always defined)

| Scenario | Host behaviour | Client behaviour | Recovery |
|---|---|---|---|
| Power loss / outage | Service stops; journal/WAL durability protects committed data | Offline mode: cache reads, outbox writes; sync state visible | Boot → service auto-start → client reconnect push-then-pull |
| Restart after outage | Auto-start on boot (approved mechanism) | Pending ops queue; no data loss | Verify health endpoint; reconcile |
| Disk failure | Authoritative store lost | Offline editing continues; outbox preserved | Restore from secondary backup (pending O-13) or rebuild from client outbox/cache with owner confirmation; wipe-and-resync |
| Storage full | Writes rejected with typed error; backups pause | Sync shows error state; local work continues | Free space per runbook; prune per approved retention |
| Overheating / thermal | Throttle/shutdown possible on old hardware | Offline mode | Clean vents; monitor; owner decides hardware action |
| OS updates | Scheduled reboots | Offline during reboot; auto-reconnect | Apply only approved distro updates; reboot window shown for approval |
| Network change / IP change | Tailscale identity stable across networks | Reachability check; sync resumes | No DHCP reservation needed (overlay addressing) |
| Sleep / hibernation | Must be disabled (pending approval) | Host appears unreachable → offline mode | Apply approved power settings |
| Battery / charger failure | Old battery may not hold charge; treat as UPS-less | Offline mode | Owner hardware decision; runbook notes graceful-shutdown threshold (proposed with S5) |
| Tailscale outage / coordination down | Existing P2P sessions may persist; new connections may fail | Offline mode; retry | Re-auth per Tailscale procedure; no public fallback ever |

## 6. Security operations

- Firewall: default-deny inbound; allow only tailnet interface + the one API port (+ Tailscale outbound UDP). EXACT rules shown to owner before any change.
- Tokens: per-device bearer tokens; server stores hashes only; client secret in macOS Keychain. Issuance/rotation/revocation procedure defined with S2 and executed only on owner approval. No token values ever in logs/progress.md/source control.
- Host disk encryption (LUKS) APPROVED [D-026] for at-rest protection of DB + backup copies — applied at the separately-gated install (exact partitioning/encryption design shown first).
- Audit/error logging without secrets; no content dumps.
- Exposure rule: no public port forwarding, public listener, public DNS, or additional remote-access software without a separate security design + explicit approval.

## 7. Change control

- Every change to power, BIOS, firewall, router, OS settings, service config, or credentials: show exact intended changes → owner approval → execute → record result in progress.md (no secrets).
- Incident log: date, symptom, action, outcome — kept here or in progress.md without secrets.
- Restore drills: monthly [D-024]; each drill recorded with result.
- This runbook is completed incrementally in S1–S5; nothing here authorizes execution by itself.