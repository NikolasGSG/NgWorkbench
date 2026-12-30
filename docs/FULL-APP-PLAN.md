# NgWorkbench — Full App Development Plan

Local-first, fully local (D-038) single-machine app. One authoritative SQLCipher DB
(Keychain key, D-030), user-owned project folders, multi-window (D-014/D-032), no
server, no sync, no network. This plan covers all six studios, every view/tab, and
all three integration ports (browser, Spotify, VS Code). It is a plan only — no code
changes are authorized by this document. Each studio stage below requires separate
owner approval before implementation, per the progress.md plan-before-change rule.

Sources: ARCHITECTURE.md, DECISIONS.md (D-001…D-038), PHASE-SEQUENCE.md,
TRACEABILITY.md, development_plan.md (vision catalogue, Stage 0–8), RELOCALIZATION-PLAN.md.

Invariants preserved throughout (never to be invented around):
- Local-only: no server, Tailscale, API, outbox, conflict journal, or sync cursor (R2 complete).
- SQLCipher at rest (D-013); raw 32-byte Keychain key (D-030); rusqlite 0.44.0 bundled-sqlcipher, SQLite ≥ 3.54.0 (D-021/D-028).
- File-backed content (D-011/D-015): notes Markdown in project folders; DB holds metadata + relative paths only; DB is never the sole copy of authored content.
- Relative paths under one user-chosen project root; relocation = one root-path update (D-011).
- Trash-only file deletion (D-011/P-12); soft-deleted records recoverable (P-12); no permanent erase.
- Multi-window: N full-workspace windows, independent per-window context, shared data, workspace-changed broadcast (D-014/D-032).
- Shortcut map (D-032/O-02): Cmd+K palette, Cmd+1–6 studios, Cmd+W close tab, Cmd+\ inspector, Cmd+Shift+N new window; non-palette shortcuts yield to text fields.
- Typed error taxonomy (P-11/D-027): Validation, NotFound, Conflict, PermissionDenied, Io, Db, Migration, IntegrationUnavailable, Cancelled.
- Module boundaries (P-02/D-027): commands → services → repositories; no studio→studio imports; core-api is the single IPC door; core-api only imports @tauri-apps/api; invoke only in core-api/client.ts.
- Plain CSS custom properties, no UI framework (D-007); field-station design tokens (sidebar 232px, inspector 300px, Bitter/IBM Plex Sans, Tabler icons).
- No placeholders/stubs/mock data/TODOs in shipped code; every feature has tests (cargo test + vitest) before a stage is considered complete.
- No commits/pushes (owner commits personally); no machine/network/credential actions; no secrets in logs/source/progress.md.

---------------------------------------------------------------
1. SHARED SHELL & WORKSPACE (already delivered — baseline)

Shell layout per window: Sidebar (232px) | WorkArea (tabs + active surface) | hideable Inspector (300px).
- Sidebar: studio navigation (6 studios), project switcher, create project, global search, integration-port status (disconnected), local backup export/validate/restore, deleted projects, version.
- WorkArea: per-window ordered artifact tabs (D-032); active tab surface wins over selected studio placeholder; tab open/close/activate; right-neighbour focus on close.
- Inspector: selection title + outgoing/backlinks/broken-count (D-016).
- CommandPalette (Cmd+K): filter studios/commands; Enter navigates and closes.
- Shortcuts (D-032): Cmd+K, Cmd+1–6, Cmd+W, Cmd+\, Cmd+Shift+N.
- Window session persistence: active project/studio, ordered tabs + active tab, inspector state; logical restore, deleted-target dropping, corrupt-state fallback; no geometry.
- workspace-changed broadcast after every mutation; all windows refresh.
- DB: lazy open on first command (Keychain), app_data_dir/ngworkbench-cache.db, WAL, foreign_keys=ON, user_version=4.

Not part of this plan (deferred per vision): VS Code embedding as editor engine, browser engine choice beyond ports, AI, multi-user collaboration, scheduled export.

---------------------------------------------------------------
2. STUDIO-BY-STUDIO VIEWS & TABS

Each studio registers a manifest (id, title, navLabel, order, routes, creation actions). The shell hosts manifests without knowing internals; adding a studio requires no core change (P-07).

---------------------------------------------------------------
2.1 PLAN STUDIO (Asana-class project/portfolio management — vision Stage 1)

Domain records already in schema (0001): category, template, project, phase, milestone, task (+parent_task_id, estimate_minutes, status, priority, dates), task_dependency, checklist_item, time_entry, tag+taggings, decision_log. Estimates, actual time, dependencies from day one (D-011).

Views/tabs (each artifact = a tab):
- Project dashboard: goal, status, milestones, next actions, files, recent activity; portfolio/cross-project views.
- Project setup (guided): goal, scope, outcomes, constraints, stakeholders, success criteria; project type (School/Software/Personal/Research/custom); folder mapping.
- Task system: list view + Kanban columns (same records, not duplicates); status/priority/due/estimate/parent/checklist/phase; dependencies + critical path; today view (due/overdue); backlog + prioritization; saved views; recurring tasks (rules agreed first).
- Milestones & phases: stages + dated outcomes; schedule impact preview before date shifts.
- Time tracking: timer by task, manual entries, timer recovery, weekly planner, estimates vs actuals, time reports.
- Decision log: decisions, dates, context, options, consequences.
- Rules/automation: status transitions + phase gates; rule preview; manual approval steps; safeguards (loops/conflicts/excessive actions).
- Portfolio dashboard (cross-project): status, deadlines, workload, progress; project health rules (late/stalled/blocked/inactive); progress reports; weekly review; capacity planning; goal tracking; estimate learning.

Acceptance: complete Asana-class parity workflows (vision Stage 1) before calling Plan competitive. Required workflows pass on 13.7.8 Intel, offline, keyboard accessible, with recovery + performance tests.

---------------------------------------------------------------
2.2 CREATE STUDIO (documents/slides/spreadsheets/canvas — vision Stage 2/3)

Rule: file-backed content (D-015). DB row = metadata + relative path; authored bytes live in user folders (Markdown for notes now; documents/slides/spreadsheets in documented formats later). Editors are NOT part of this milestone (D-003 out of scope); this studio provides the container, file registry, and creation actions — actual editors ship on later roadmaps with owner-approved format/fidelity targets.

Views/tabs:
- Document container: title, metadata (relative path, size, mtime), created/updated, links; open-in-external-editor (OS default) action.
- Slide container, spreadsheet container, canvas container: same container pattern per format; editor selection decided later per owner.
- Templates: reusable starting structures (folders, phases, tasks, example content).
- Cross-reference editor: link to headings/figures/tasks/milestones/other documents (artifact graph).
- Import/export wizard: supported formats + fidelity limits documented before implementation (no silent content loss).

Acceptance: Word/PowerPoint/Excel-class parity matrices for required workflows (vision Stage 2/3); formats/fidelity targets owner-approved before editor implementation.

---------------------------------------------------------------
2.3 RESEARCH STUDIO (knowledge base — vision Stage 2)

Records: notes (metadata + Markdown file), research source library (source details, links, excerpts, tags, project relevance), reading notes (annotations + summaries + citation), decision log, meeting notes, backlinks, knowledge graph.

Views/tabs:
- Note list + detail: title, relative path, tags, project, links.
- Linked notes / backlinks: which items link to this note (D-016).
- Source library: save source details, links, excerpts, tags; reading notes vs source distinction (quotation vs generated).
- Knowledge graph: visualize connections among notes, documents, tasks, sources, decisions (artifact graph).
- Reference checks: broken links, missing source details, unlinked decisions.
- Templates: research/meetings/ideas/bugs/retrospectives formats.

Acceptance: Notion-class block-based/wiki parity for required workflows; local-first ownership; files usable outside app.

---------------------------------------------------------------
2.4 BUILD STUDIO (VS Code integration — vision Stage 5)

Integration only — no editor engine embedded (D-003). VS Code = coordinated companion window; no embedding claim without validated feasibility/licensing/security (O-07).

Views/tabs:
- Repository links: associate a local Git repo with a project (no moving).
- Git status panel: branch, changed files, recent commits.
- Commit-to-task links: explicit user-chosen matching rules.
- Open in VS Code: repo/folder/selected file + project+task context; return-navigation reference.
- VS Code status: installed/running/connected + fallback when absent.
- Dev commands: stored build/test/run with explicit consent + output handling.
- Issue/bug tracker: bugs with reproduction, severity, environment, linked tasks.
- Release tracker: versions, changes, known issues, release checks.
- Code snippets + dev environment notes.

Acceptance: preserves real VS Code workflow; context carried between workspace and VS Code; return navigation. Studio delivery order owner-approved.

---------------------------------------------------------------
2.5 OPERATE STUDIO (meetings/contacts/data/automation/Spotify focus — vision Stage 5/6)

Views/tabs:
- Meetings: planner (agenda, participants, date, linked items), agenda builder, minutes, action-item capture → linked tasks, contact directory, communication log, email/message links (external, no hosting), follow-up reminders, review packets, meeting history.
- Calendar: tasks/milestones/time blocks by day/week/month; optional calendar integration (provider/privacy/conflict rules approved first).
- Data analysis: structured datasets, survey/form builder, import review, analysis notebooks, metric definitions, quality checks, charts/dashboards, exports, source-to-result links, reproducibility record.
- Automation: event-action rules, library, preview, manual approval, scheduled local actions, file organization suggestions, task rollover, template improvement, history, safeguards.
- AI assistance: OFF by default; explicit provider + credentials (owner-approved); project-aware drafting with explicit source selection; task breakdown; research synthesis; editing suggestions (never overwrite original); status summary; local search assistant; data boundary controls; audit trail (provider, input scope, output, approved action). No AI without owner approval (vision).

Spotify is an integration port, not Operate content (see 4).

---------------------------------------------------------------
2.6 DELIVER STUDIO (review/package/export/preserve — vision Stage 8)

Views/tabs:
- File & version management: project snapshots (portable archive of data+files at milestone), duplicate/large-file review (ask before cleanup), export wizard (manifest), import wizard (preview + map).
- Reporting: progress reports, status reports, portfolio export.
- Delivery center: assemble artifacts/documents/files into reviewed handoff/release package.
- Security & recovery: backup export/validate/restore (already Phase 5), restore drills, Trash management, privacy controls (data location, external connections, AI, telemetry visible/configurable).
- Closeout: final deliverables, unresolved tasks, retrospective, archive choices; lifecycle states (Idea/Active/Paused/Done/archived) with owner-approved transitions.

---------------------------------------------------------------
3. INTEGRATION PORTS (interfaces → implementations)

Ports are registered as disconnected/unavailable; no network calls, no external app launches, no web page loads until owner approves each port. Port contract (P-11): id, display name, status ∈ {unavailable, disconnected, connected, error}, permission scope, capabilities, last error, timeout policy. Secrets → Keychain (P-09), never DB/logs/source.

3.1 Browser port (O-05) — engine TBD, owner approval required before implementation
- Surface: navigate/capture/download/save-to-project; isolation boundary (separate webview + data store when implemented).
- Constraints: WKWebView on Ventura receives no WebKit updates and is not Chrome parity evidence; extension/profile/password/privacy/dev-tools/security-update compatibility validated + owner-approved first; may impact baseline — ask first.
- Views: browser tab/panel; save page link/title/capture date/notes; bookmarks/reading list by project/folder/tag/status; web clipping (excerpt + source URL + date, source vs notes distinction); privacy controls (permissions, stored session data, clearing); download handling (ask destination, offer to file into active project).
- Status UI in sidebar.

3.2 Spotify port (O-06) — compliant companion player only
- Surface: play/pause/skip/volume/now-playing metadata + required attribution.
- Constraints: OAuth + Premium eligibility + current developer-policy verification before implementation; no music content retention; never a competing player or clone of Spotify core experience; offline/unavailable states clear.
- Views: compact player panel; playback controls; project focus music (optional playlist association).
- Status UI in sidebar.

3.3 VS Code port (O-07) — coordinated companion window
- Surface: open repo/folder/file with project+task context; return-navigation reference; availability detection (installed/running) with fallback.
- Constraints: coordinated window model; no embedding claim without validated feasibility/licensing/security; optional extension bridge undecided.
- Views: launch from project; status indicator; fallback when VS Code absent.
- Status UI in sidebar.

Integration failure handling (catalogue item 21.30): core project work usable when any port unavailable; unavailable ports show status, never block core work.

---------------------------------------------------------------
4. PHASING & APPROVAL GATES

Every stage: plan entry in progress.md → owner approval → implement (TDD, tests first) → verify (cargo test + vitest + tsc+vite build + tauri dev smoke) → checkpoint → owner acceptance gate → commit (owner personally). No stage begins without explicit owner command.

Stage A — Plan studio core (project/task/milestone/dependency/time/decision/rule views + Kanban + list + today/backlog/saved views). Depends on: none (domain schema exists). Gates: Plan parity required workflows.
Stage B — Create studio containers (document/slide/spreadsheet/canvas containers + templates + cross-reference + import/export wizard). Gates: format/fidelity targets owner-approved; no silent content loss.
Stage C — Research studio (notes + source library + reading notes + backlinks + graph + reference checks + templates). Gates: Notion-class required workflows.
Stage D — Build studio (VS Code port + repo links + git status + commit-task + open-in-VS Code + status + dev commands + issues + releases + snippets + env notes). Gates: VS Code integration feasibility/licensing/security approval (O-07).
Stage E — Operate studio (meetings/calendar/data/automation + AI off-by-default with boundary controls). Gates: calendar/provider/privacy/conflict approval; AI provider approval before any AI code.
Stage F — Deliver studio (snapshots/duplicate review/export/import wizards/reporting/delivery center/security-recovery/closeout). Gates: none new (reuses Phase 5 backup boundary).
Stage G — Integration port implementations: Browser (O-05), Spotify (O-06), VS Code (O-07) — each separately approved; status UI + failure handling. Gates: engine/policy/feasibility approval per port.
Stage H — Stabilization (vision Stage 8): performance targets (AR-23, owner-set), accessibility review, large-project tests, format round-trips, offline tests, security review, studio handoff guide updates.

Server workstream S1–S5: CANCELLED by D-038; not in this plan.

---------------------------------------------------------------
5. TESTING & VERIFICATION STANDARD (every stage)

- Rust: cargo test (domain, persistence, repositories, graph, search, files, backup, keys, workspace, core_logic) — green, no warnings.
- Frontend: npx vitest run — green; one test file per new pure module beside the module.
- Build: npm run build (tsc --noEmit + vite build) — no TS errors.
- Tauri: npm run tauri:dev launch smoke — clean start, port 5173 freed after.
- Visual: owner inspects (headless limit); verification states exactly what was/was not verified.
- No untested compatibility claims; documentation facts vs tested facts labelled.
- Dependency inventory each stage (no unapproved deps); secret-logging greps clean.

---------------------------------------------------------------
6. CONSTRAINTS RECAP (from D-038 + architecture)

- No server/network code; no axum/tailscale/socket deps.
- Single local SQLCipher DB; Keychain sole key; sqlite ≥ 3.54.0 pin.
- File-backed content; relative paths; Trash-only; one root relocation.
- Multi-window; typed errors; core-api single IPC door; no studio→studio imports.
- Plain CSS; field-station tokens; provisional until owner bundling.
- Owner commits personally; no commits were made in that block; plan-before-change in progress.md.

---------------------------------------------------------------
7. NEXT ACTION (owner decision)

Confirm which studio/stage to begin (A = Plan recommended as the foundation per vision Stage 1), and approve the plan-before-change entry for that stage. No code is written until you confirm.
