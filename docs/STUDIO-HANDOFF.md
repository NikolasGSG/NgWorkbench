# NgWorkbench — Studio Handoff Guide + Phase 6 Verification/Security Review

Phase 6 artifact · 2026-12-29 · Status: client milestone (master phases 0–6) implemented; Phase 6 acceptance gate pending owner. Companion: ARCHITECTURE.md, DECISIONS.md (D-001…D-035), PHASE-SEQUENCE.md, SERVER-OPERATIONS.md, TRACEABILITY.md.

## 1. What exists (client milestone)

Tauri 2 + React 19 + TypeScript client (`NgWorkbench/`), macOS 13.0+ target on Intel (developed/tested on 13.7.8; 13.0 itself unverified, D-010). Phases 0–3 accepted (D-012/D-029/D-031), Phase 4 accepted (D-033), Phase 5 accepted (D-035). Shipped surface:

- Multi-window shell (D-014/D-032): per-window artifact tabs, active project/studio, inspector, persisted logical session (`window_session`, schema v3), Cmd+K palette, Cmd+1–6/Cmd+W/Cmd+\/Cmd+Shift+N shortcuts.
- Domain + repositories (project/task/note/file_ref CRUD, soft-delete + restore), artifact graph (`artifact_link` with backlinks/broken detection), settings KV, FTS5 search (bm25, rebuild-on-search).
- Durable outbox + conflict journal + sync contracts vs MockHost (real host at S3); sync-state UI (synced/pending/offline/conflict) driven by real counts (`reachable=false` until S3).
- Filesystem service: scan/rescan-reconcile (missing reported+kept), relocation, import rename-copy, Trash-only moves, file-backup queue (push at S3/S4).
- Backup boundary: manual encrypted cache export (refuse-overwrite), validation, outbox-guarded restore.
- Integration ports: registry + status UI only (browser/Spotify/VS Code disconnected; interfaces per ARCHITECTURE §10, no implementations).

Explicitly NOT in this milestone: specialist studio features, server S1–S5 (Debian install, axum API, real sync, server backups, hardening), browser engine, Spotify connection, VS Code launch/embedding, AI, multi-user collaboration, conflict resolution actions.

## 2. Phase 6 verification evidence (2026-12-29)

| Check | Command | Result |
|---|---|---|
| Rust tests (full) | `cargo test` (src-tauri) | **70 passed, 0 failed, 1 ignored** (live-Keychain; see §5) |
| Phase 6 gate tests | `cargo test --test phase6_gates` | 5/5: outage durability across restart; wipe-and-resync rebuild via MockHost pull; version negotiation accept/reject; restore drill (export→mutate→guard→drain→swap); no plaintext/raw/hex key in cache file |
| Frontend tests | `npm run test` (NgWorkbench) | 38/38 (state 12, shortcuts 7, palette 3, manifest 4, sync-state 6, errors 6) |
| Build | `npm run build` (tsc + vite) | PASS, 61 modules |
| Dev launch | `npm run tauri:dev` | Vite ready, `Running target/debug/ngworkbench`, no errors/panics; port 5173 free after stop. Visual/interactive inspection NOT done headlessly — owner check invited |
| Boundary audits | greps (§4) | clean (see below) |

Earlier phase evidence (commands + results) is in progress.md checkpoints 2026-12-28 17:28 (O-10), 2026-12-29 15:21 (Phase 3), 17:13 (Phase 4), 17:22 (Phase 5, incl. live v2→v3 migration).

## 3. Security review (client side, Phase 6)

Server-side review (tailnet bind, firewall, token auth, LUKS) is S5 work and is **not** claimed here.

| Area | Finding |
|---|---|
| Listening exposure | **None.** `grep TcpListener/UdpSocket/std::net` over `src-tauri/src` → no matches. The client opens no sockets; sync `reachable` is hardcoded false until S3. |
| Secrets at rest | Client cache key = raw 32-byte `getrandom` key, hex in macOS Keychain via keyring `apple-native` (service `NgWorkbench`, account `cache-db-key`, D-030). Key material exists only as locals fed to `PRAGMA key/rekey`; no println/console.log anywhere in `src/` or `src-tauri/src` (grep clean); error paths do not embed key values. Gate test proves the encrypted cache file contains neither a plaintext canary, the raw key bytes, nor the hex key. Wrong-key open fails (O-10 + gate tests). |
| Transport | No network code exists yet. S3 must implement D-017/D-020/D-023 exactly (tailnet-only bind TCP 8790, per-device tokens — hashes server-side, secrets Keychain client-side, WireGuard E2E). Do not improvise transport. |
| CSP | `tauri.conf.json` allows `'unsafe-inline'` for script/style (required by the Vite dev preamble/HMR). Production `dist/index.html` contains **zero** inline scripts/styles and `src/` has no inline `style={}` props, so a stricter production CSP is feasible — but a single static CSP serves dev+prod, and splitting it needs build-time config work that cannot be visually verified headlessly. **Accepted risk for this milestone; hardening path: introduce a production CSP variant (script-src 'self') before any distribution, then verify dev+prod visually.** `default-src 'self'` still blocks remote code; `connect-src` is limited to ipc/localhost dev ports. |
| IPC boundary | `@tauri-apps/api` imported only in `core-api/{client,events,window}.ts`; `invoke` only in `core-api/client.ts` (grep clean). Capability file grants `core:default` to `main`/`workspace-*` only. |
| Module boundaries | Studio placeholders import nothing; only central `studios/index.ts` registers components. No studio→studio imports (grep clean). Rust layering commands→core→repositories→persistence holds; persistence is the only DB door, files service the only project-FS door. |
| Dependencies | Direct Rust deps (lockfile): rusqlite 0.44.0 (bundled-sqlcipher → SQLCipher 4.21.0/SQLite 3.54.1, ≥3.54.0 CVE-2026-119375 patched, D-021/D-028; community sqlcipher-src provenance accepted), tauri 2.13.1, tauri-build 2.8.1, serde 1.0.230, serde_json 1.0.157, uuid 1.30.0, keyring 3.6.3, getrandom 0.3.4. Frontend direct: react 19.3.1, react-dom 19.3.1, @tauri-apps/api 2.13.0, @tauri-apps/cli 2.13.1, vite 7.3.8, vitest 3.2.7, typescript 5.9.3, @vitejs/plugin-react 4.7.0. No dependency changed since D-030 approvals. No `cargo audit` run (offline; advisory db not fetched) — pin compliance rests on the D-021/D-028 evidence. |
| Platform | macOS 13.0 behaviour unverified (D-010 accepted); Ventura receives no WebKit/security updates (recorded in ARCHITECTURE §14). Safari 16.6 JS/CSS ceiling applies to frontend code. |
| Data-loss guards | Restore refused while outbox pending (tested); export refuses overwrite (tested); migrations forward-only with safety copy; Trash-only physical deletion; missing files reported not dropped (D-034). |

## 4. Building a studio on this platform

1. **Register, don't wire.** Add the studio id/title/navLabel/order to the central definitions in `src/studios/index.ts` (manifest type in `src/studios/manifest.ts`). The shell renders nav + surface from the registry; a studio component is a default-export React component under `src/studios/<id>/`. Never import another studio.
2. **Backend access only via core-api.** Use `command<T>(name, args)` and `onEvent` from `src/core-api/`; mirror wire types in `src/core-api/types.ts`. Never import `@tauri-apps/api` in studio/shell code. Mutations emit `workspace-changed`; subscribe via `onEvent(WORKSPACE_CHANGED_EVENT, …)` to refetch.
3. **Workspace context.** `useWorkspace()` gives per-window `activeStudio`, `activeProjectId`, `tabs`/`activeTab`, `openArtifact(ref, {newWindow})` (D-032 clarified semantics), `registerTabTitle`, inspector state, `syncStatus`, palette/conflict UI state. Cross-studio navigation = `openArtifact({entity_type, entity_id})`; links between records = `create_link`/`list_backlinks`/`list_outgoing` commands (artifact graph, D-016).
4. **Rust side.** New command = thin adapter in `src-tauri/src/commands/mod.rs` (validation + DTO mapping only) delegating to `src-tauri/src/core/`: pure `domain` rules (no Tauri/I/O), repositories (SQL + outbox enqueue in the same transaction for every local mutation, D-018), `persistence` (only DB door). Register in `generate_handler!` + `DbState` managed state (already wired). Schema changes = new numbered migration file + bump `LATEST_SCHEMA_VERSION`; never edit applied migrations.
5. **Sync contract (until S3).** Mutations enqueue `Op {op_id UUIDv7, entity_id, entity_type, base_revision, payload JSON, client_ts}`. Server (future) applies atomically with base-revision check; stale → conflict journal keeps both versions — resolution UI semantics are **not yet owner-approved**; do not invent keep-local/take-host behaviour. Handshake incompatibility must surface as an explicit upgrade-required error, never silent mutation.
6. **Files.** Authored content stays file-backed in user-owned project folders (relative POSIX paths, D-011/D-015). DB stores metadata/refs only. File ops go through the filesystem commands (scan/rescan/import/Trash); never delete permanently — Trash only.
7. **Errors.** Throw/return the typed taxonomy (`Validation, NotFound, Conflict, PermissionDenied, Io, Db, Migration, IntegrationUnavailable, Cancelled`, PascalCase on the wire) via `errorMessage()` in UI. Status UI uses shape+text, never colour alone.
8. **Ports.** Browser/Spotify/VS Code are registry entries only. Real connections need their own owner-approved roadmaps (O-05 engine feasibility vs Ventura WKWebView first; O-06 Spotify policy/OAuth; O-07 VS Code window vs bridge model). Core work must never block on a port.
9. **Tests.** Rust: integration tests in `src-tauri/tests/` (temp encrypted DBs, test keys, MockHost — never live Keychain/network). Frontend: Vitest node-env pure-logic suites beside code. Run `cargo test`, `npm run test`, `npm run build`, `npm run tauri:dev` before claiming completion (verification before completion, engineering discipline notes).

## 5. Known limitations / deferred register

- **Visual QA pending owner:** navigation, tabs, palette, files section, backup controls launched clean but were not visually inspected headlessly in Phases 4–6.
- **Live Keychain** round-trip remains the single `#[ignore]`d test (needs user interaction); runtime init was exercised in dev smokes (cache created/migrated).
- **Server workstream S1–S5** all remain: Debian 13 install approval (D-022, gated), O-11 Linux SQLCipher build verification, S3 sync + conflict-resolution semantics (owner decision needed), S4 server backups (online-backup API is invalid for SQLCipher — use VACUUM INTO/export/checkpoint-copy) + file-backup push/retention, S5 firewall/token-rotation/hardening.
- **Performance targets (AR-23)** were never set by the owner; no measurements-vs-targets claim is made. O-10's hardware perf baseline is still open.
- **CSP hardening** before distribution (§3) and the **app-data path naming** flag (`~/Library/Application Support/com.ngworkbench.app/` via bundle id vs D-008's literal `NgWorkbench/` wording) await owner awareness/decisions.
- **Design tokens/icon** remain provisional placeholders pending the final field-station spec bundling (fonts Bitter/IBM Plex are named stacks with system fallbacks today).

## 6. Commands

```bash
# from NgWorkbench/
npm run tauri:dev        # dev shell (first DB command touches Keychain)
npm run test             # vitest (38 tests)
npm run build            # tsc --noEmit + vite build
cargo test --manifest-path src-tauri/Cargo.toml   # 70 passed + 1 ignored
```

Acceptance gates: Phases 0–5 accepted by owner (D-012, D-029, D-031, D-033, D-035). Phase 6 / client milestone acceptance pending owner (this document + progress.md 2026-12-29 checkpoint are the gate evidence).
