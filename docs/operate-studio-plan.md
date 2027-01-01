# NgWorkbench — Operate Studio Build Plan

Status: **PROPOSAL (2026-12-31) — plan only, awaiting owner approval and the
Stage E gate answers. No source code changed.** Work log: `progress.md`.
Related: `docs/FULL-APP-PLAN.md` §2.5 and §4 (Stage E), `docs/DELIVER-STUDIO-PLAN`
(separate file), existing studio plans (`docs/research-studio-plan.md`,
`docs/build-studio-plan.md`) and `docs/editors-upgrade-plan.md`.
Scope: `NgWorkbench/src/studios/operate/`, new operate-owned backend modules,
and additive DB migration `0016_operate_studio.sql`.
Out of scope for this plan: Deliver (`docs/deliver-studio-plan.md`), the
remaining Create editor slices E10–E19, and any change to existing file
formats.

---

## 1. Goals, non-goals, outside the local app

### Goals

1. Turn the 9-line placeholder (`src/studios/operate/index.tsx`) into the
   studio defined by `docs/FULL-APP-PLAN.md` §2.5: Meetings and contacts,
   Calendar, Data analysis, Automation, and an AI area that stays OFF under
   the Stage E gate.
2. Keep everything local: no network code, no calendar/email/AI provider
   calls, no accounts, no telemetry. The app stays one SQLCipher database plus
   user-owned project folders (D-011/D-038).
3. Keep authored content file-backed: meeting minutes, analysis notebooks, and
   retrospectives are ordinary Markdown `note` files; datasets are RFC 4180 CSV
   files opened by the existing container spreadsheet editor; charts and
   reports are derived outputs.
4. Reuse the shared platform, never duplicate it: artifact graph, FTS5 search
   plumbing, `files.rs` as the project-file door, existing CSV container
   editor, note editor/service, Plan's rule engine, tags, settings, workspace
   tabs, typed errors, and dialogs/guards from the shared shell.
5. Keep the documented file formats and all existing files unchanged. Only
   additive DB tables are added.
6. Keep the quality bars: typed `AppError` kinds, pure tested logic where it
   matters, keyboard access, labelled controls, visible focus, consistent
   wording, clear limits, caps on large inputs, and documentation updated per
   slice.

### Non-goals (this plan)

- Spotify player — an integration port (FULL-APP-PLAN §3.2), not Operate
  content; the port stays disconnected.
- External calendar providers (Google/CalDAV/iCloud/OS Calendar), `.ics`
  import/export, or any synchronization. Stage E gate: provider/privacy/
  conflict approval first (Q2).
- Sending email or hosting messages; the app records links to external
  messages only.
- Hosted or multi-user surveys/forms; forms are local data-entry forms that
  append validated rows to a dataset.
- AI providers or any AI code. Stage E gate: "AI provider approval before any
  AI code". AI stays off; the conditional slice O-AI exists only if the owner
  approves a provider (Q1).
- A second spreadsheet editor or formula engine. Datasets reuse the existing
  CSV container + spreadsheet editor; quality checks do not evaluate formulas.
- Background daemons, OS notifications, or timers. "Scheduled" local actions
  run only while the app is open and only on an explicit user action.

### Outside the local app

Calendar provider integration, email/message synchronization, web fetching,
remote backup, and AI calls are outside the local app and remain gated. The
only external hand-off is the user clicking an explicit **Open link** action
for a validated `http(s):`/`mailto:` URI (delegated to the OS default handler)
and the existing "Open" actions for files.

---

## 2. Evidence read, and where documents disagree

Read before writing: `docs/FULL-APP-PLAN.md` §2.5/§4/§5/§6; `development_plan.md`
§11–§18 and §21; `docs/ARCHITECTURE.md`; `docs/DECISIONS.md`; the Research,
Build, and editors plans/usage guides; `progress.md` through E9;
`src/studios/operate/index.tsx`; `src/studios/index.ts`; the shell
(`ArtifactSurface`, `Inspector`, `CommandPalette`, `WorkArea`, `Tabs`,
`Sidebar`); workspace context/state; `core-api/types.ts`; Rust
`core/{rules,automation,reports,reporting,health,portfolio,schedule,civil,
containers,create_studio,research,research_studio,files,graph,search,settings,
editor_workspace,editor_store,backup,build_ai,workspace,persistence,
repositories,domain}.rs`; `commands/mod.rs`; `lib.rs`; migrations 0001–0015;
tests (persistence, repositories, rules, automation, research_studio,
create_studio, editor_workspace, container_search); `src/studios/plan/*` and
`src/studios/create/SpreadsheetEditor.tsx`, `src/studios/research/*`.

### Document disagreements — newer evidence wins

| Topic | Older text | Picked |
|---|---|---|
| Who owns meeting notes | FULL-APP-PLAN §2.3 lists "meeting notes" under Research | Research plan (§4 F16) already decided: **meeting planning stays Operate**; Research keeps only the `Meeting` note template. Operate owns the planner/minutes; a meeting's minutes are an ordinary Markdown note (existing template) so Research search/editor still works. |
| Automation ownership | FULL-APP-PLAN §2.5 lists Automation under Operate | Stage A already built the task event-action rule engine in Plan (`core/rules.rs`, `core/automation.rs`, `RulesView.tsx`). **Plan keeps rule authoring; Operate adds the missing automation pieces** (library copy, local checks, file organization suggestions, task rollover, combined history) — no duplicate rule CRUD. |
| Calendar | FULL-APP-PLAN §2.5 lists Calendar under Operate | Plan already has a week planner (`WeeklyPlanner.tsx`: tasks due, tracked time, schedule task, manual time entry). **Operate owns day/week/month calendar + time blocks**; Plan's week view stays (same records, no duplicate data). |
| "approved time blocks" | FULL-APP-PLAN §11 item 1 | No time-block table exists. Operate adds a local `time_block` table; Plan's `time_entry` stays tracked time. |
| AI | FULL-APP-PLAN §2.5 includes AI assistance; Build BN-9 built AI chat for Build | Build's approval covered Build chat only. Stage E says "AI provider approval before any AI code": **Operate ships with AI off and no AI code** unless the owner approves Q1. |
| Contacts data scope | development_plan §12 item 5: "if the owner approves this data scope" | Plan asks Q3; recommended scope is local-only project contacts in the encrypted DB. No contacts code before the answer. |
| Snapshot/status | `progress.md` header is stale (2026-12-29) | Tail checkpoints (2026-12-31, through E9) win: schema `LATEST_SCHEMA_VERSION = 15`, migrations 0001–0015 on disk, cargo 395 passed / 0 failed / 1 ignored, Vitest 475 passed (47 files), build pass. **Not re-run for this planning-only turn.** |

---

## 3. Current state and gaps (file evidence)

| Area | Evidence | Gap |
|---|---|---|
| Operate studio | `src/studios/operate/index.tsx` is a 9-line placeholder; registered order 5 in `src/studios/index.ts`. | No views, state, tests, or studio styles. |
| Meetings | No meeting/contact/agenda/action/log/follow-up/review-packet tables (migrations 0001–0015). Notes (`note` + Markdown), `Meeting` note template (`core/research.rs:203`), tasks, decisions, tags, artifact graph, and note tabs exist. | Entire meeting workflow and contact directory are greenfield. |
| Calendar | Plan `WeeklyPlanner.tsx` (one local week by day: tasks due, tracked time, schedule task by setting due date, log manual time entry); tasks have `start_date`/`due_date`; milestones have `due_date`; `time_entry` exists; `core/civil.rs` has pure date helpers. | No day/month views, no calendar events for milestones, no time blocks, no calendar provider/file exchange. |
| Data analysis | No dataset/form/metric/analysis tables. Create has a CSV container kind (`core/containers.rs`) and a full spreadsheet editor (`SpreadsheetEditor.tsx`, 2 MiB cap, undo/redo, find, formula bar). `files.rs` has `read_text_file` (2 MiB, UTF-8), `scan_project`, `export_copy`, `copy_file_new_verified`. | No dataset schema, import review, quality checks, local forms, metric definitions, charts, analysis records, or dataset exports. |
| Automation | Plan rule engine: `core/rules.rs` (triggers `task_created`, `status_changed`, `status_gate`, `manual`; actions set status/priority/estimate/due; safeguards; preview; proposals) and `core/automation.rs` (atomic create/status flows, preview/run-now, approve/reject, run history); `RulesView.tsx` UI. | No automation library/copy, no scheduled local actions, no file organization suggestions, no task rollover, no template improvement proposals, no combined history with non-rule actions. |
| AI assistance | `core/build_ai.rs` exists for Build chat (`build.ai.*` settings, Keychain account `build-ai-api-key`, `ai_chat_session`/`ai_chat_message`/`ai_audit`, migration 0013) — Build-approved only. | No Operate AI; gated by Stage E. No AI code in this plan without Q1 approval. |
| Graph / shell integration | `core/graph.rs::target_exists` whitelist: project/task/note/research_source/container/milestone/phase/decision_log/file_ref/category/template/checklist_item/time_entry/tag. `core/workspace.rs::tab_target_active` handles project/task/note/research_source/decision_log/container + `build_file`. `ArtifactSurface` branches container/build_file/note/research_source/project/task/decision_log. `open_artifact_in_new_window` maps studio by type (default `plan`). `Inspector` resolves known titles. `CommandPalette` lists projects/tasks/notes/sources/containers. `core/search.rs` rebuilds project/task/note/research_source/file_ref rows. | New entity types (meeting, contact, dataset) can be linked only after the graph whitelist; meeting tabs need workspace/shell/Inspector/palette/new-window additions; search index does not include meetings/datasets. |
| Schema / process | `persistence.rs`: `LATEST_SCHEMA_VERSION = 15`, migrations 0001–0015; safety copy before upgrade. Existing file formats unchanged. | Next free migration number **0016** (re-check on disk at build). One additive migration for all Operate tables. |
| Tests baseline | E9 checkpoint: `cargo test` 395 passed / 0 failed / 1 ignored; `cargo check --all-targets` clean; `npx vitest run` 47 files / 475 passed; `npm run build` PASS; `tsc` clean. | Not re-run for this plan. Every Operate slice adds its own Rust and Vitest suites. |

---

## 4. Feature decisions

Values: **Keep**, **Change**, **Drop**, **Ask owner** (question # in §11).

| # | Feature | Decision | Reason / scope |
|---|---|---|---|
| F1 | Meeting planner: agenda, participants, date, linked items | **Keep** | `meeting` row + participants + agenda items + minutes note link + linked project items via the artifact graph. |
| F2 | Agenda builder from open questions, decisions, tasks | **Change** | Deterministic suggestions from open/overdue tasks, undecided decisions, and open follow-ups; the user selects items and may add free-text items. No AI generation. |
| F3 | Meeting minutes | **Keep** | Minutes are an ordinary Markdown note (`note` row + file under `notes/`, existing Meeting template) linked by `meeting.minutes_note_id`; edited in the existing note tab; searchable as a note. |
| F4 | Action-item capture → linked tasks | **Keep** | Creates a task through `automation::create_task` (rules and recurring logic fire as for any task), sets an optional due date and owner contact, and records a `meeting_action` link. |
| F5 | Contact directory | **Ask owner (Q3)** | Recommended scope: local-only, project-scoped contacts in the encrypted DB: name, organization, role, email, phone, short notes. Never fetched, sent, or synced. No code before approval. |
| F6 | Communication log | **Keep** | Calls/emails/messages/meetings/other with occurred time, summary, optional contact/meeting link. |
| F7 | Email/message links | **Change** | Store one validated link text (`http(s):` or `mailto:`, max 2048 chars); never fetch or copy message content. Explicit **Copy link** and **Open link** (OS handler via a whitelisted scheme check). |
| F8 | Follow-up reminders | **Keep** | `follow_up` rows (title, optional contact/meeting, due time, open/done). Overdue follow-ups are flagged in the Follow-ups view and local checks; no OS notification. |
| F9 | Review packets | **Change** | `review_packet` + `review_packet_item` over openable artifacts (task, note, container, decision, source, meeting); items show resolved labels and open tabs. **Copy outline** produces derived Markdown; no new file format. |
| F10 | Meeting history | **Keep** | All live meetings of the project, newest first, text/date/status filter; meeting titles join the global search index; minutes body is searchable through the existing note search. |
| F11 | Day/week/month calendar | **Keep** | Local views over tasks (due date, else start date), milestones (due date), and time blocks; keyboard previous/today/next. Do not remove Plan's weekly planner. |
| F12 | Time blocks | **Change** | New `time_block` table (title, start, end); create/delete with overlap warning (pure helper). View-only planning; never writes CSV or other files. |
| F13 | Calendar integration (providers, `.ics`) | **Ask owner (Q2) / Drop for v1** | Recommended: local calendar only, no provider sync and no calendar file exchange in v1. Any later `.ics` export/import is a separate approved slice. |
| F14 | Structured datasets | **Change** | A dataset is an ordinary CSV **container** (`kind='spreadsheet'`, file `datasets/<slug>.csv`) plus a `dataset` row (description) and `dataset_field` schema rows. Editing reuses the existing spreadsheet editor/history/backup/Trash/search. |
| F15 | Survey/form builder | **Change** | Local `dataset_form`: choose dataset fields/order/labels; **Fill form** validates one row and appends it to the dataset CSV through the safe container-save path (mtime+size check, backup/snapshot, conflict if changed). No hosted or multi-user forms. |
| F16 | Data import review | **Keep** | Pick a local CSV/TSV file; bounded preview (≤2 MiB, UTF-8, no NUL) shows columns, inferred types, missing counts, row count, and sample; confirm creates the dataset container + CSV copy + schema. Never overwrites; nothing is written before confirm. |
| F17 | Analysis notebooks | **Keep** | Ordinary Markdown note with an "Analysis notebook" starter (formulas/code/results sections), created by the Operate service; linked to its dataset via the artifact graph. |
| F18 | Metric definitions | **Keep** | `metric_definition` CRUD: name, definition, calculation/method, optional source dataset/field. Plain text only; links via the graph. |
| F19 | Data quality checks | **Keep** | Read-only checks over the dataset CSV + schema: missing required, invalid number/date/boolean/choice, value outside min/max, duplicate unique values, duplicate rows; row numbers listed. Cells starting with `=` are reported as "formula not evaluated" and not type-checked. No auto-fix. |
| F20 | Charts and dashboards | **Change** | Pure TS aggregation + hand-rolled SVG: count/sum/avg/min/max of a numeric column grouped by a text/choice/boolean column, plus a project progress panel (open/done/overdue tasks, milestone counts). View state only (not saved to CSV). Exports: dataset CSV copy and chart SVG to a chosen folder. |
| F21 | Source-to-result links + reproducibility record | **Keep** | Graph links from dataset to notebook/container/note; each chart/dataset export writes an append-only `analysis_record` row (dataset, title, method, source mtime/size, output type/id/path, app version, time). |
| F22 | Automation library | **Change** | Copy an existing rule + its actions to another project (new ids, same trigger/conditions/approval/actions) through the existing rule commands/service; library view lists active-project rules with a "Copy to project…" action. No separate rule store. |
| F23 | Scheduled local actions | **Change** | No timers/daemon. **Run checks now** on explicit click lists overdue follow-ups, overdue open tasks, open form reminders, and unregistered project files; nothing changes unless the user applies an action below. Last-run time kept in `settings` (`operate.automation.last_check`). |
| F24 | File organization suggestions | **Keep (with approval)** | Compare `files::scan_project` with live `file_ref` paths; suggest a destination folder by extension (`notes/`, `documents/`, `datasets/`, `spreadsheets/`, `imports/`, else project root). Nothing moves automatically; explicit **Move and register** uses `files::rename_file_under_root` + creates the `file_ref` + logs an undoable `automation_run`. |
| F25 | Task rollover | **Change** | Preview open tasks whose due date is in the past; choose **+1 day** or **next local Monday**; apply in one transaction through `repositories::set_task_due_date`-equivalent writes, log previous due dates in `automation_run`, and offer **Undo** (restores previous due dates; disabled after undo or if the run was changed externally). No rollover of tasks without a due date. |
| F26 | Template improvement proposals | **Drop from Operate** | Retrospective lives in Deliver closeout; v1 keeps ideas in the retrospective note (a manual edit) and applies no template changes. Revisit if the owner wants a proposal queue. |
| F27 | Automation history and safeguards | **Change** | One history list combining existing `rule_run` rows with new `automation_run` rows (kind, summary, time, undone state). Safeguards: preview before apply, explicit confirm for moves/rollover, one undo per run, no background loops, bounded scans and caps. |
| F28 | AI assistance | **Ask owner (Q1) / gated** | Recommended: OFF in this pass — the Data/Automation views state AI is off; no provider settings or API calls are added. Conditional slice O-AI only after explicit owner approval of provider, boundary, cost, and audit. |

---

## 5. Format, dependency, and locality split

### No change to existing file formats

- Markdown notes, slide outlines, CSV containers, canvas JSON, and the container
  folder history stay byte-compatible. Nothing adds frontmatter, sidecars, or
  markers to an existing file.
- Meeting minutes, analysis notebooks, and retrospectives are new ordinary
  Markdown **notes** (`note` row + file under `notes/`, collision-free).
- Datasets are new RFC 4180 CSV files under `<project>/datasets/<slug>.csv`
  with a `container` row (`kind='spreadsheet'`) so the existing spreadsheet
  editor, editor history, backups, app Trash, library, and container search
  apply unchanged. A dataset is created only after the user confirms the
  import or creation; an existing file is never overwritten.
- Charts (SVG), copied datasets (CSV), and review-packet outlines are derived
  outputs written to a user-chosen folder (or clipboard), never into project
  files.
- View state (calendar day/week/month choice, chart selectors, filters) is
  never persisted to project files; the only setting is the last local-check
  time.

### DB schema change (not a file-format change)

One additive migration, **`0016_operate_studio.sql`** (number re-checked on disk
at build time; expected 0016 after 0015), `LATEST_SCHEMA_VERSION` 15 → 16.
Safety copy runs before the upgrade through existing machinery. Existing rows
and tables are untouched.

```sql
CREATE TABLE contact (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  name TEXT NOT NULL,
  organization TEXT NOT NULL DEFAULT '',
  role TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  notes TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_contact_project ON contact(project_id);

CREATE TABLE meeting (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  title TEXT NOT NULL,
  starts_at INTEGER NOT NULL,
  duration_minutes INTEGER NOT NULL DEFAULT 60,
  location TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'planned'
    CHECK (status IN ('planned','held','cancelled')),
  minutes_note_id TEXT REFERENCES note(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_project ON meeting(project_id, starts_at);

CREATE TABLE meeting_participant (
  id TEXT PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meeting(id),
  contact_id TEXT REFERENCES contact(id),
  name TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT 'attendee'
    CHECK (role IN ('organizer','attendee')),
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_participant_meeting ON meeting_participant(meeting_id);

CREATE TABLE meeting_agenda_item (
  id TEXT PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meeting(id),
  text TEXT NOT NULL,
  entity_type TEXT,
  entity_id TEXT,
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_agenda_meeting ON meeting_agenda_item(meeting_id);

CREATE TABLE meeting_action (
  id TEXT PRIMARY KEY,
  meeting_id TEXT NOT NULL REFERENCES meeting(id),
  task_id TEXT NOT NULL REFERENCES task(id),
  owner_contact_id TEXT REFERENCES contact(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_meeting_action_meeting ON meeting_action(meeting_id);

CREATE TABLE communication_log (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  contact_id TEXT REFERENCES contact(id),
  meeting_id TEXT REFERENCES meeting(id),
  kind TEXT NOT NULL DEFAULT 'other'
    CHECK (kind IN ('email','call','message','meeting','other')),
  occurred_at INTEGER NOT NULL,
  summary TEXT NOT NULL,
  link_uri TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_comm_log_project ON communication_log(project_id, occurred_at);

CREATE TABLE follow_up (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  contact_id TEXT REFERENCES contact(id),
  meeting_id TEXT REFERENCES meeting(id),
  title TEXT NOT NULL,
  due_at INTEGER,
  status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','done')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_follow_up_project ON follow_up(project_id, status);

CREATE TABLE review_packet (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  meeting_id TEXT REFERENCES meeting(id),
  title TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE review_packet_item (
  id TEXT PRIMARY KEY,
  packet_id TEXT NOT NULL REFERENCES review_packet(id),
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  label TEXT NOT NULL DEFAULT '',
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_review_packet_item_packet ON review_packet_item(packet_id);

CREATE TABLE time_block (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  title TEXT NOT NULL,
  start_ts INTEGER NOT NULL,
  end_ts INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_time_block_project ON time_block(project_id, start_ts);

CREATE TABLE dataset (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  container_id TEXT NOT NULL UNIQUE REFERENCES container(id),
  description TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_dataset_project ON dataset(project_id);

CREATE TABLE dataset_field (
  id TEXT PRIMARY KEY,
  dataset_id TEXT NOT NULL REFERENCES dataset(id),
  name TEXT NOT NULL,
  field_type TEXT NOT NULL DEFAULT 'text'
    CHECK (field_type IN ('text','number','date','boolean','choice')),
  required INTEGER NOT NULL DEFAULT 0,
  unique_value INTEGER NOT NULL DEFAULT 0,
  choices_json TEXT NOT NULL DEFAULT '[]',
  min_value REAL,
  max_value REAL,
  position INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_dataset_field_dataset ON dataset_field(dataset_id);

CREATE TABLE dataset_form (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  dataset_id TEXT NOT NULL REFERENCES dataset(id),
  title TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  field_ids_json TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_dataset_form_project ON dataset_form(project_id);

CREATE TABLE metric_definition (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  name TEXT NOT NULL,
  definition TEXT NOT NULL DEFAULT '',
  calculation TEXT NOT NULL DEFAULT '',
  source_dataset_id TEXT REFERENCES dataset(id),
  source_field TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE analysis_record (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  dataset_id TEXT REFERENCES dataset(id),
  title TEXT NOT NULL,
  method TEXT NOT NULL DEFAULT '',
  source_version TEXT NOT NULL DEFAULT '',
  output_entity_type TEXT NOT NULL DEFAULT '',
  output_entity_id TEXT NOT NULL DEFAULT '',
  output_path TEXT NOT NULL DEFAULT '',
  app_version TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_analysis_record_project ON analysis_record(project_id, created_at);

CREATE TABLE automation_run (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES project(id),
  kind TEXT NOT NULL CHECK (kind IN ('rollover','file_move')),
  summary TEXT NOT NULL,
  changes_json TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL,
  undone_at INTEGER,
  revision INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_automation_run_project ON automation_run(project_id, created_at);
```

Wire sample for a meeting (new entity, after):

```json
{ "id": "018…", "project_id": "018…", "title": "Weekly review",
  "starts_at": 1798761600000, "duration_minutes": 60, "location": "Room 2",
  "status": "planned", "minutes_note_id": "018…", "participants": [],
  "agenda_items": [], "actions": [], "created_at": 0, "updated_at": 0,
  "deleted_at": null, "revision": 0 }
```

### Needs a new dependency

**None.** CSV parsing/serialization, type/date validation, duplicate
comparison, SVG chart building, and Markdown outline building are pure
Rust/TypeScript over existing crates. Existing `reqwest`/`notify` (added by
Build work) are not used by Operate.

### Outside the local app

Calendar providers/OS calendar, email sending, web fetching, Spotify,
multi-user forms, and AI providers. None are implemented here; each needs its
own owner approval (Q1/Q2, and the existing port gates).

---

## 6. Feature specifications

Conventions: typed `AppError` kinds (Validation/NotFound/Conflict/Io/Db…) shown
via `errorMessage()`; mutations emit `workspace-changed`; active-project gate
("Select a project…") like Plan/Research/Build; labelled controls; status uses
shape + text; bounds and caps stated in messages; no silent truncation.

### 6.1 Meetings, agenda, minutes, action items (F1–F4, F10)

- **User sees:** Operate → **Meetings** tab. List (newest/soonest first) with
  title, date/time, status, participant count, minutes link; filter text,
  date range, status. Create form: title, date/time (local), duration 5–1440
  minutes, location, participants (pick contact or type a name), status.
  Opening a meeting shows **Meeting detail** (in-panel or `meeting` workspace
  tab — see §7): edit fields, participants, agenda items (reorder up/down,
  add free text, **Add from project**: open tasks, undecided decisions, open
  follow-ups with suggested reasons), **Create minutes note** / **Open
  minutes**, **Capture action item** (title, optional due date, owner contact),
  linked tasks list, and delete (soft-delete with confirm; minutes note stays).
- **Behavior:** meeting titles: trimmed 1–160 chars; `starts_at` finite ms;
  status enum. Participants snapshot the display name, with optional contact
  id (a deleted contact leaves the name). Agenda items: 1–200 chars free text
  or an entity reference with a label snapshot. Agenda builder suggestions are
  pure: overdue open tasks first, then high/urgent open tasks, then open
  follow-ups, then decisions with `decided_at` null; duplicates prevented by
  entity key. **Create minutes note** uses the existing Research note service
  with template `meeting` (starter already contains sections), inserts the
  note under `notes/` collision-free, and sets `minutes_note_id`; a failed row
  update removes the just-created file (existing create pattern). **Open
  minutes** opens the note tab (`openArtifact`), where the normal note editor,
  save guards, and search apply. **Capture action item** calls
  `automation::create_task` (task rules and recurrence fire as usual) with the
  project, then sets the due date when given, then inserts `meeting_action`
  (owner contact optional). Action capture never edits minutes text.
- **Stored:** `meeting`, `meeting_participant`, `meeting_agenda_item`,
  `meeting_action`; minutes in a Markdown `note` file. Optional artifact links
  meeting→task/note/decision via existing graph commands.
- **Edges:** project deleted → NotFound; missing minutes note file → meeting
  detail shows "Minutes file missing" and routes to the note problem panel;
  long agenda lists are capped at 200 items with a refusal; times are stored
  UTC ms and displayed local; duplicate action task creation prevented per
  button click (no idempotency token needed; created task id is recorded).

### 6.2 Contacts, communication log, follow-ups (F5–F8)

- **User sees:** **Contacts** tab: contact table (name, organization, role,
  email, phone, open follow-ups) with create/edit/delete (two-step confirm).
  Contact detail shows communication log entries (newest first: kind, time,
  summary, link) and follow-ups. Add-log form: kind, occurred date/time,
  contact, optional meeting, summary, link URI. **Follow-ups** tab: open /
  done / overdue groups with due date, contact, source meeting; add/edit,
  mark done/reopen, delete. Link URI shows **Copy link** and **Open link**
  (disabled unless scheme is `http`, `https`, or `mailto`).
- **Behavior:** contact name 1–120 chars; organization/role ≤ 120; email/phone
  short text (trimmed; no format guessing beyond length/control chars);
  notes ≤ 2,000 chars. Log summary 1–500 chars; occurred time finite ms; link
  URI ≤ 2,048 chars, trimmed, validated scheme; never fetched. Follow-up title
  1–160 chars; `due_at` optional ms; status open/done. Contacts are
  project-scoped; a contact with live links cannot be hard deleted (only
  soft-deleted; rows keep the id; display falls back to the stored name
  snapshot). **Open link** builds an OS command only for the whitelisted
  schemes and returns `Validation` otherwise; it never opens WebViews in-app.
- **Stored:** `contact`, `communication_log`, `follow_up`.
- **Edges:** unknown contact/meeting id → Validation/NotFound; deleting a
  contact leaves log rows readable (contact name resolved as "Deleted
  contact"); no automatic email; all times stored UTC ms.

### 6.3 Review packets (F9)

- **User sees:** within Meetings, **Review packets**: create packet (title,
  optional meeting), add items via a picker over openable artifacts (tasks,
  notes, containers, decisions, research sources, meetings) with labels,
  reorder, remove; open item buttons; **Copy outline** copies a derived
  Markdown outline (title, date, item labels + `type:id` refs, empty
  "Questions" section) to the clipboard; packet delete with confirm.
- **Behavior:** packet title 1–160 chars; items capped at 100; each item stores
  `entity_type`/`entity_id`/`label` snapshot; opening a deleted target shows
  the existing "no longer exists" surface. No file is written by the app for a
  packet; the outline is derived text.
- **Stored:** `review_packet`, `review_packet_item`.
- **Edges:** duplicates in a packet are allowed only once per `type:id`;
  missing targets are shown with "(missing)" and remain removable.

### 6.4 Calendar and time blocks (F11–F13)

- **User sees:** **Calendar** tab with **Day / Week / Month** views (local
  timezone): navigation Previous / Today / Next, keyboard arrow support, and
  a day agenda list. Events: tasks (due date, else start date; open tasks
  only by default with a "show closed" toggle), milestones (due date), and
  time blocks (start–end). Create time block form: title, start date/time,
  end date/time; delete with confirm. An overlap with another block shows a
  warning (still allowed after confirm).
- **Behavior:** pure TS calendar module computes local day/week/month grids,
  event bucketing, and overlap detection (no new date library). Time blocks
  require `end_ts > start_ts`, duration ≤ 24 h, title 1–160 chars; project
  scope validated. Local calendar only; no provider/file exchange (Q2).
- **Stored:** `time_block`; tasks/milestones/time entries are read from
  existing tables (no duplicate calendar rows).
- **Edges:** empty project shows empty state with hints; events outside the
  visible period are not rendered; month grid capped to 6 weeks; DST handled
  by local `Date` arithmetic in the pure module and tested with fixed
  timezone-offset inputs.

### 6.5 Datasets, import review, quality checks (F14, F16, F19)

- **User sees:** **Data** tab, **Datasets** section: table of datasets (title,
  file path, field count, row count, open/edit, delete = Trash the CSV
  container, open quality checks). **New dataset** form: title + optional
  description; creates an empty dataset CSV and schema with no fields yet.
  **Import CSV/TSV**: source path + delimiter (comma/tab), preview panel shows
  row count, columns with inferred types, missing counts, and up to 10 sample
  rows; user edits field names/types/required/unique/choices/min/max, then
  **Import** creates the dataset (collision-free `datasets/<slug>.csv`, exact
  preview bytes or normalized CSV? — keep exact UTF-8 text bytes; delimiter
  kept as chosen only for parsing, stored file is CSV comma-escaped and
  re-serialized deterministically from parsed rows) and schema in one action.
  **Edit fields** panel edits the schema; **Open table** opens the CSV
  container tab (existing spreadsheet editor). **Quality checks** lists
  findings grouped by field/row.
- **Behavior:** dataset title 1–160 chars; field names trimmed 1–64 chars,
  unique per dataset (case-insensitive); field types text/number/date/boolean/
  choice; choice values trimmed, non-empty, unique, ≤ 64 chars; min/max only
  for number with min ≤ max; required/unique flags. CSV parsing is RFC 4180
  with quoted fields and embedded newlines; row width padded/trimmed to field
  count with a notice; import cap 2 MiB and 100,000 rows; empty file → one
  empty row? (no: zero data rows allowed; headers come from field schema).
  Preview never writes; import writes the CSV file first, then dataset +
  field rows in a transaction; DB failure removes the new file; import uses
  exact parsed rows serialized with CSV escaping and LF. Quality checks:
  required empty, type invalid (number parse, YYYY-MM-DD real date, boolean
  true/false/yes/no/1/0), choice not allowed, min/max, unique duplicates,
  duplicate full rows; cells starting `=` are counted separately as
  "formula not evaluated" and skipped for type checks; caps: up to 500
  findings with a "more" count.
- **Stored:** `dataset`, `dataset_field`; CSV container row/file under
  `datasets/`; no changes to existing formats.
- **Edges:** missing/unreadable dataset file → problem notice with Open
  external hint; external edit changes row count (checks read the current
  file); trashed container hides dataset from list until restored; schema
  edits never rewrite existing rows.

### 6.6 Forms, notebooks, metric definitions, analysis records (F15, F17–F18, F20–F21)

- **User sees:** **Forms** section: create local form (dataset, title,
  description, ordered subset of fields with labels), list forms; **Fill
  form** renders labelled inputs (select for choice, checkbox for boolean,
  date input for date), validates, appends one row to the dataset CSV, and
  shows the saved row number. **Notebooks**: **New analysis notebook**
  creates a Markdown note (starter: Question / Data / Method / Calculations /
  Results) and opens it; list notebooks linked to the dataset. **Metrics**:
  CRUD list (name, definition, calculation, source dataset/field).
  **Charts**: select dataset, group-by field, value field + aggregation
  (count/sum/avg/min/max) → hand-rolled SVG bar or line chart; project
  progress panel; **Export SVG** and **Export CSV copy** choose a destination
  folder; **Record** rows appear in the dataset's analysis history.
- **Behavior:** form title 1–160 chars, at least one field; fill-form values
  validated with the same pure rules as quality checks; append runs the safe
  container save path (`editor_workspace` save semantics with expected
  mtime/size, backup/snapshot, conflict on external change; content stays
  ≤ 2 MiB); form append serializes the whole CSV deterministically. Chart
  aggregation is pure TS with fixed caps (up to 50 categories; others grouped
  as "Other"); SVG escapes labels, uses token-compatible plain colors from a
  fixed palette (no raw CSS colors in app styles; SVG export uses explicit
  presentation attributes), no scripts/remote refs. `analysis_record` written
  on chart SVG export and CSV copy (dataset mtime/size at export time,
  method, output path, app version). Metric names 1–120 chars, definition
  1–2,000 chars.
- **Stored:** `dataset_form`, Markdown notebook notes, `metric_definition`,
  `analysis_record`; exported SVG/CSV files in the chosen destination folder
  via a new `files::export_text_file` helper (collision-free create-new, max
  8 MiB, never overwrites). Graph links dataset↔notebook/container.
- **Edges:** dataset missing → form export/fill refuses with a clear message;
  no fields → fill form disabled; chart with non-numeric value field → refused
  with a message; SVG export failure writes no partial file (temp + rename or
  create-new only with cleanup).

### 6.7 Automation (F22–F25, F27)

- **User sees:** **Automation** tab: (a) **Rule library** — table of the
  active project's rules (name, trigger, actions, enabled) with **Copy to
  project…** (target live project select); after copy, a notice names the new
  rule; switching project shows it. (b) **Run checks now** button + last-run
  time + grouped findings: overdue follow-ups, overdue open tasks, unregistered
  project files (suggested destination + reason), and task-rollover preview
  with **+1 day / Next Monday** and **Apply rollover**. (c) **History** list:
  rule runs (`rule_run`) and local runs (`automation_run`) newest first, with
  **Undo** on eligible rollover/file-move runs.
- **Behavior:** rule copy validates the target is live and different from the
  source, duplicates rule + actions with fresh ids and same enabled state?
  (recommended copy as paused? — copy keeps settings but starts paused so the
  owner reviews it; notice says so). File move: suggestion computed by
  extension; **Move and register** confirms, calls
  `files::rename_file_under_root`, creates a `file_ref` if none exists, logs
  `automation_run` with `{from, to, file_ref_id, created_ref}`; undo moves the
  file back, removes the created `file_ref` (soft-delete), and restores the
  path; if the destination or source changed since, undo refuses with a
  message. Rollover: only open (`todo`/`in_progress`) tasks with `due_date`
  before now; `+1 day` from each task's own due date (not from today) or next
  local Monday from today; one transaction updates tasks and writes one run
  with previous due dates; undo restores them only if every task still has the
  rolled date and is not deleted. Check scan caps: 5,000 files, 500 tasks,
  500 follow-ups with a truncated notice. No timers; `settings` stores
  `operate.automation.last_check`.
- **Stored:** existing `rule`/`rule_action`/`rule_run`; `automation_run`;
  `settings` last-check key; `file_ref` for registered moves.
- **Edges:** no overdue items → "Nothing to roll over"; empty folder scan →
  "No unregistered files"; undo after external changes refuses cleanly;
  deleting a project hides its runs.

### 6.8 AI assistance (F28 — OFF, gated)

- **User sees:** a short status line in the Data/Automation area when no AI is
  approved: "AI assistance is off. No content leaves this Mac." No provider
  fields, no send button.
- **Behavior:** none. No AI commands, no network calls, no provider settings,
  no Keychain entries in this pass.
- **Conditional O-AI (only after explicit owner approval):** reuse the
  OpenAI-compatible provider pattern proven by `core/build_ai.rs` (explicit
  enable, base URL/model in `settings`, key only in Keychain, 120 s timeout,
  1 MiB response cap, metadata-only audit rows, explicit source selection,
  preview before any change, never overwrite originals). Requires the owner
  to name the provider, data boundary, and cost model first.

---

## 7. Architecture

Layering unchanged: commands (thin) → services → repositories → DB;
`files.rs` remains the only project-file OS door; no studio-to-studio imports
in the frontend; `core-api/client.ts` is the only `invoke`; plain CSS tokens
only; one additive migration.

### Frontend (new unless marked shared)

| File | Contents |
|---|---|
| `src/studios/operate/index.tsx` (replace) | Tab shell: Meetings / Contacts / Follow-ups / Calendar / Data / Automation, active-project gate like Plan/Build. |
| `src/studios/operate/MeetingsView.tsx` | Meeting list/filter/create, meeting detail (edit, participants, agenda builder, minutes link, action capture, packets), review packets. |
| `src/studios/operate/MeetingSurface.tsx` | `meeting` workspace-tab surface (loads meeting by id, renders detail; exported for the shell like `ContainerEditor`/`NoteEditor`). |
| `src/studios/operate/ContactsView.tsx` | Contacts CRUD, communication log, follow-ups with link validation display. |
| `src/studios/operate/CalendarView.tsx` | Day/week/month local calendar, time-block form, overlap confirm. |
| `src/studios/operate/DataView.tsx` | Datasets (create/import preview/fields/open table/checks), forms + fill form, metrics, notebooks, charts + export, analysis history. |
| `src/studios/operate/AutomationView.tsx` | Rule library copy, run checks, rollover preview/apply/undo, file suggestions + move, combined history. |
| `src/studios/operate/operate-format.ts` (+ `.test.ts`) | Pure validation/labels/agenda suggestions/link scheme/open-command builder/review-packet outline; mirrors Rust constants. |
| `src/studios/operate/operate-calendar.ts` (+ `.test.ts`) | Pure local calendar grid/bucketing/overlap helpers. |
| `src/studios/operate/operate-data.ts` (+ `.test.ts`) | Pure CSV parser/serializer mirror (for preview display where needed), type/quality display helpers, chart aggregation + SVG builder. |
| `src/studios/operate/operate.css` | Token-only studio styles (imported by `index.tsx`, Build precedent). |
| `src/core-api/types.ts` *(shared, append)* | `Contact`, `Meeting`, `MeetingParticipant`, `MeetingAgendaItem`, `MeetingAction`, `CommunicationLogEntry`, `FollowUp`, `ReviewPacket`, `TimeBlock`, `Dataset`, `DatasetField`, `DatasetForm`, `MetricDefinition`, `AnalysisRecord`, `AutomationRun`, DTOs for previews/checks/charts/import. |
| `src/shell/ArtifactSurface.tsx` *(shared)* | `meeting` branch → `MeetingSurface`. |
| `src/shell/Inspector.tsx`, `CommandPalette.tsx` *(shared)* | Meeting/contact/dataset title resolution; palette entries for meetings of the active project. |
| `src/design/shell.css` | Only if a shared class is needed; studio styles stay in `operate.css`. |

### Backend

| File | Contents |
|---|---|
| `src-tauri/src/core/operate.rs` *(new, pure)* | Constants/validation limits; title/participant/agenda/contact/log/follow-up/time-block validation; agenda suggestions; open-link scheme validation + OS open command builder; review-packet outline builder; rollover date computation; automation summaries. No I/O. |
| `src-tauri/src/core/operate_data.rs` *(new, pure)* | RFC 4180 CSV parser/serializer (quoted fields, embedded newlines, CRLF handling); field type/number/date/boolean/choice validation; type inference; quality checks with row numbers; form-row validation; deterministic CSV rebuild; caps. No I/O. |
| `src-tauri/src/core/operate_studio.rs` *(new service)* | Meetings/participants/agenda/actions (uses `automation::create_task`), minutes note creation via `research_studio` note service (same core, no TS import), contacts/log/follow-ups/packets, time blocks, calendar source loading, local checks/rollover/file moves (via `files.rs`), rule copy (via `automation`/repositories), automation history/undo. Owns all disk coordination through `files.rs`/`editor_workspace`. |
| `src-tauri/src/core/data_studio.rs` *(new service)* | Dataset create/import/list/edit fields/delete (trash container), CSV container creation (file first, row second, cleanup on failure), preview bounded read (via `files.rs` helper), quality checks, forms + fill-form safe append via `editor_workspace` save, metric definitions, analysis records, chart export (`files::export_text_file`), notebook note creation. |
| `src-tauri/src/core/repositories.rs` *(shared, append)* | CRUD/soft-delete for contact, meeting (+participants/agenda/actions), communication_log, follow_up, review_packet (+items), time_block, dataset (+fields/forms), metric_definition, analysis_record, automation_run; list helpers with project scope. |
| `src-tauri/src/core/files.rs` *(shared, append)* | `read_external_text_preview(path, max_bytes)` bounded UTF-8/no-NUL read for import review; `export_text_file(dest_dir, file_name, content, max_bytes)` collision-free create-new export (temp + verify or create_new with cleanup); any needed under-root copy helper reused from existing `copy_file_new_verified`/`resolve_under_root`. |
| `src-tauri/src/core/graph.rs` *(shared, 3 lines)* | `meeting`, `contact`, `dataset` in `target_exists` whitelist. |
| `src-tauri/src/core/workspace.rs` *(shared)* | `meeting` in `tab_target_active`. |
| `src-tauri/src/core/search.rs` *(shared)* | Add meeting titles (+ contact names, dataset titles) metadata rows to `rebuild_index` so sidebar search finds them. |
| `src-tauri/src/commands/mod.rs` *(shared, append section)* | Thin adapters for every command below; `open_artifact_in_new_window` gains `meeting` (project via meeting row, studio `operate`). Mutations emit `workspace-changed`. |
| `src-tauri/src/lib.rs` *(shared)* | Register the new commands. |
| `src-tauri/migrations/0016_operate_studio.sql` *(new)* | §5 tables; number re-checked at build. |
| `src-tauri/src/core/persistence.rs` *(shared, 2 lines)* | Include migration; `LATEST_SCHEMA_VERSION` 15 → 16. |
| `src-tauri/src/core/mod.rs` *(shared)* | `pub mod operate; pub mod operate_data; pub mod operate_studio; pub mod data_studio;`. |

### Commands (names are camelCase on the wire, snake_case in Rust)

- Meetings: `create_meeting`, `list_meetings`, `get_meeting`, `update_meeting`,
  `delete_meeting`, `add_meeting_participant`, `remove_meeting_participant`,
  `add_meeting_agenda_item`, `remove_meeting_agenda_item`,
  `reorder_meeting_agenda_item`, `suggest_meeting_agenda`,
  `create_meeting_minutes`, `create_meeting_action`, `list_meeting_actions`.
- Contacts/log/follow-ups: `create_contact`, `list_contacts`,
  `update_contact`, `delete_contact`, `create_communication_log`,
  `list_communication_log`, `delete_communication_log`, `create_follow_up`,
  `list_follow_ups`, `set_follow_up_status`, `delete_follow_up`,
  `open_external_link`.
- Review packets: `create_review_packet`, `list_review_packets`,
  `get_review_packet`, `delete_review_packet`, `add_review_packet_item`,
  `remove_review_packet_item`, `reorder_review_packet_item`.
- Calendar: `create_time_block`, `list_time_blocks`, `delete_time_block`.
- Data: `create_dataset`, `import_dataset_preview`, `import_dataset_confirm`,
  `list_datasets`, `get_dataset`, `update_dataset`,
  `delete_dataset` (Trash container), `list_dataset_fields`,
  `update_dataset_field`, `add_dataset_field`, `remove_dataset_field`,
  `run_dataset_quality_checks`, `create_dataset_form`, `list_dataset_forms`,
  `update_dataset_form`, `delete_dataset_form`, `fill_dataset_form`,
  `create_metric_definition`, `list_metric_definitions`,
  `update_metric_definition`, `delete_metric_definition`,
  `create_analysis_notebook`, `list_analysis_records`,
  `export_dataset_csv`, `export_chart_svg`.
- Automation: `copy_rule_to_project`, `run_operate_checks`,
  `apply_task_rollover`, `apply_file_move_suggestion`,
  `list_automation_history`, `undo_automation_run`.

### Storage paths

- Notes (minutes/notebooks): `<project>/notes/<slug>.md`, collision-free, via
  existing note row/file conventions.
- Datasets: `<project>/datasets/<slug>.csv` + a `container` row
  (`kind='spreadsheet'`, same relative path).
- Exports (chosen by the user, never inside the app's control): chart SVG,
  dataset CSV copies via `files::export_text_file` (collision-free, no
  overwrite, 8 MiB cap).
- DB only: tables in §5; `settings` key `operate.automation.last_check`.
- No new app-data folders are introduced.

### Safety, compatibility, recovery

- All DB mutations run under the existing `DbState` mutex. Create-style flows
  write the file first and remove it if the row insert fails; delete uses
  soft-delete and Trash the CSV container (never permanent erase); rename/undo
  flows verify the current path before moving.
- Minutes/notebooks use the existing note editor guards and conflict rules
  (mtime+size); form fills and field edits never touch existing rows; dataset
  import/CSV creation never overwrites an existing path.
- External link opening is whitelisted by scheme and delegates to the OS
  default handler; no network code is added to the app.
- Existing files/rows: untouched. Migration is additive with safety copy;
  tests prove a v15 store upgrades to v16 with data intact and FK/CHECK
  constraints enforced.

---

## 8. Slices in build order

Each slice: plan entry in `progress.md` before code → tests first → code →
four gates (`cargo test --no-fail-fast`, `cargo check --all-targets`,
`npx vitest run`, `npm run build` from `NgWorkbench/`) → real-numbers
checkpoint in `progress.md` → `docs/OPERATE-USAGE.md` update → one
independent audit round when the slice is accepted (owner may group audit
rounds, as with earlier slices).

| Slice | Content | Tests / acceptance |
|---|---|---|
| **O1** | Migration `0016_operate_studio.sql` (all tables in §5), `LATEST_SCHEMA_VERSION` 16, persistence migration test; pure `core/operate.rs` + `core/operate_data.rs`; repositories section; `operate_studio.rs` meetings/contacts/log/follow-ups/packets/time blocks services; `files.rs` preview/export helpers; commands + lib registration; graph/workspace/search hooks; `tests/operate.rs` + `tests/operate_data.rs` + persistence test. | Rust: validation/bounds, CSV round-trips (quotes/newlines/CRLF), type inference/checks, agenda suggestions, link schemes, packet outline, rollover date math; service create/list/update/soft-delete, minutes note create + cleanup, action creates task with rules, contact/log/follow-up lifecycle, packet items, time blocks; migration v15→v16 keeps rows + table checks. Commands compile. |
| **O2** | Operate shell `index.tsx` (tabs + gate) + `operate.css`; `operate-format.ts` + tests; `MeetingsView.tsx` + meeting detail; `MeetingSurface.tsx`; contacts/log/follow-ups UI (`ContactsView.tsx`); shared shell wiring (ArtifactSurface meeting branch, Inspector, palette, workspace/new-window); `docs/OPERATE-USAGE.md` skeleton. | Vitest pure tests; build/typecheck; `tauri:dev` owner check: create contact/meeting, add agenda from tasks/decisions, create minutes, capture action → task exists and opens, meeting tab restore, packet outline copy. |
| **O3** | Calendar: `operate-calendar.ts` + tests; `CalendarView.tsx`; time-block service commands wired; overlap warning; day/week/month navigation; keyboard. | Pure tests for grid/bucketing/overlap/DST cases; cargo time-block tests (already in O1 if table there — add command/service tests here if needed); owner click-through day/week/month, create/delete block. |
| **O4** | Data backend completion: `data_studio.rs` dataset create/import preview+confirm/fields/edit/delete, quality checks, forms + fill safe append, metric CRUD, notebooks, analysis records, exports; commands + lib registration; Rust tests. | Rust: import preview limits (binary/NUL/oversize/row cap), confirm writes CSV + rows and cleans up on failure, collision-free paths, field validation/inference/checks incl. `=` skip/duplicates/min-max/choice, form append conflict on external edit + backup/snapshot via editor workspace, form validation, metrics/notebooks/records, export no-overwrite/caps. |
| **O5** | Data UI: `DataView.tsx` (datasets, import preview form, fields editor, open table, checks, forms/fill form, metrics, notebooks, analysis history); `operate-data.ts` chart aggregation + SVG builder + tests; `ChartsView` inside Data; CSV/SVG export UI; CSS. | Vitest chart/SVG escaping/caps/aggregation tests; build; owner click-through import preview → confirm → open table → checks → fill form → chart → export; CSV unchanged in spreadsheet editor. |
| **O6** | Automation: rule copy service/command + tests; local checks, file suggestions, move+register, rollover + undo, combined history service/commands + tests; `AutomationView.tsx`; CSS. | Rust: copy rule (new ids, paused, target validation), checks grouping/caps, rollover +1 day / next Monday / undo / stale refusal, file move + register + undo + refusals, history ordering; owner click-through. |
| **O7** | Final pass: `docs/OPERATE-USAGE.md` complete (safety, limits, shortcuts, what is local-only); full four gates; one independent audit round; fix worthwhile findings; append remediation checkpoint. | All gates green; audit findings addressed or recorded; owner acceptance checks listed. |
| **O-AI** (conditional) | Only if owner approves Q1: provider settings/boundary UI/audit per §6.8; explicit source selection; preview-before-apply; tests. | Refused without explicit approval; otherwise separate plan entry and gates. |

Rough order: O1 → O2 → O3 → O4 → O5 → O6 → O7. The slice size can be split
further by the owner if preferred (for example Contacts before Meetings).

---

## 9. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Scope spread across five large areas | Ordered slices; every slice ships a complete vertical feature, no stubs; AI excluded; forms/datasets constrained to local CSV reuse. |
| Contacts store personal data | Owner gate Q3; local encrypted DB only; bounded fields; never sent/synced; project export keeps contacts only as part of an explicit local bundle. |
| Duplicate spreadsheet behavior | Datasets reuse the existing CSV container + editor; Operate adds schema/checks only; no second grid editor. |
| Quality checks disagree with spreadsheet formulas | Documented: cells beginning `=` are reported as "formula not evaluated", not type-checked; raw CSV stays the source. |
| Form fill overwrites external edits | Uses the safe container save path with expected mtime+size, backup, snapshot, conflict handling. |
| Rollover/file-move undo corrupts data | Record exact before/after in `automation_run`; undo verifies current state matches the run's after-state; one undo only; no background writes. |
| Unregistered-file suggestions move the wrong file | Preview lists path, size, suggested destination + reason; explicit confirm; collision-free destination; refusal if destination exists; undo restores. |
| Large folders/CSVs freeze UI | Caps: preview 2 MiB / 100k rows; checks 500 findings; scans 5,000 files / 500 tasks / 500 follow-ups; chart 50 categories; all with visible notices. |
| Link scheme abuse / accidental WebView navigation | Whitelist `http`, `https`, `mailto` only; OS opener; never set `window.location`; `ngw://` is not accepted in Operate links. |
| Migration numbering/collision with Deliver | One migration for all Operate tables, number re-checked on disk at O1; Deliver uses the next free number after Operate (planned 0017). |
| Existing tests/structs change | New tables are additive; only shared hook lines in whitelists/search/shell; no existing DTO shape changes. |
| Headless session cannot check UI | Each slice names exact `tauri:dev` owner checks; final report states what was not viewed. |

---

## 10. Owner approval gates

- **Stage E gate (calendar/provider/privacy/conflict):** satisfied by Q2's
  answer; recommended scope is local calendar only (no provider, no file
  exchange, no conflict sync).
- **AI gate:** satisfied by Q1; recommended answer is AI OFF with no AI code
  in this pass. Any later AI work needs a separate explicit approval naming
  provider, data boundary, cost, and audit.
- **Contacts data scope:** Q3 (development_plan §12 item 5).
- **Plan approval:** implementation starts only after the owner approves this
  plan and answers Q1–Q10.

---

## 11. Open questions for the owner (recommendation each)

| # | Question | Recommendation |
|---|---|---|
| Q1 | AI assistance in Operate: keep it off with no AI code, or approve a provider now? | **Keep AI off in this pass.** No provider/Keychain/network code is added; a status line says AI is off. If you approve later, define provider, data boundary, and cost first. |
| Q2 | Calendar integration: local calendar only, or add `.ics` import/export or a provider? | **Local calendar only.** No provider sync, no `.ics` exchange in v1; decide later after the provider/privacy/conflict gate. |
| Q3 | Contact directory data scope: may contacts be stored locally? | **Yes — project-scoped contacts in the encrypted DB** with name, organization, role, email, phone, short notes. Never sent, fetched, or synced; included in an explicit local project export bundle. |
| Q4 | Dataset storage: CSV files in the project folder with a `container` row (reusable spreadsheet editor), or a separate DB-backed table editor? | **CSV container reuse.** It keeps content file-backed (D-011), reuses the tested editor/history/backup/Trash, and adds no new format. |
| Q5 | Survey/forms: local forms that append rows to a dataset CSV? | **Yes, local append only.** No hosted or multi-user forms; form fill uses the safe save path. |
| Q6 | Automation boundary: keep Plan as the rule authoring surface and add only the missing Operate pieces? | **Yes.** No second rule editor; Operate adds library copy, local checks, file suggestions, rollover, and combined history. |
| Q7 | Task rollover choices: `+1 day` from each task's due date, or next local Monday from today? | **Offer both options at run time** (preview shows the new dates; undo restores the old ones). |
| Q8 | Meeting minutes/notebooks: Markdown note files, or DB text fields? | **Markdown note files** (ordinary `note` rows/files); editable in the existing note tab and searchable. |
| Q9 | Review packets: in-app packet + copyable Markdown outline, or a generated note file? | **In-app packet + copyable outline** in v1; a "save as note" button can be added later if wanted. |
| Q10 | File organization suggestions: read-only hints, or allow an explicit "Move and register" action with undo? | **Allow explicit Move and register with confirm + undo**; never automatic, and never move without approval. |

---

*End of plan. Implementation notes: slices O1–O7 in order; update
`progress.md` plan entry before each slice and real numbers after it; create
`docs/OPERATE-USAGE.md` in O2 and keep it current through O7.*
