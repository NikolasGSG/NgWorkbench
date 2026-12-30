NgWorkbench: Full Project Operating System Vision

Product direction

NgWorkbench should grow from a project organizer into a local-first work environment where a person can plan, create, manage, review, and deliver projects without constantly switching between unrelated apps. A project should bring together its documents, presentations, data, tasks, research, files, schedule, time records, and delivery outputs. [CR-001 note 2026-12-28: "local-first" is redefined by owner decisions D-017/D-018 — the authoritative shared database lives on a dedicated host; the client keeps a non-authoritative local cache and offline write queue so core work continues offline. See "Authoritative data host (CR-001)" below and docs/DECISIONS.md ADR-001.]

The app should not attempt to rebuild every professional application at once. The long-term vision below is a product catalogue, not a commitment to ship every item in the first release. Build it in independently useful systems, preserve users’ files in accessible formats, and let the user approve scope and trade-offs before each major system begins.

This vision extends the existing development plan. It retains its local-first principles, ordinary project folders, English interface, single-user starting point, macOS Ventura and Intel target, and proposed Tauri 2, React, TypeScript, and SQLite stack unless the owner approves a change. The original five-phase MVP roadmap is too small for this broader scope and should be replaced with staged milestones after the foundational product decisions are confirmed. [CR-001 note 2026-12-28: the owner HAS approved a change — authoritative SQLite moves to a dedicated Linux host behind an authenticated API (D-017/D-019); the client stack is unchanged and its local SQLite becomes a non-authoritative cache (D-018). Offline behaviour redefined per D-018; see ADR-001.]

Product principles

•
Projects are the primary context. A project is the home for its plan, work, source material, created content, and outputs.

•
Create and edit in place. Users should be able to produce useful documents, slides, tables, diagrams, and project artifacts inside the app.

•
Files remain the user’s. Project content should be stored in ordinary folders and use documented, exportable formats wherever practical.

•
Local-first by default. Core functions should work offline. Network services, AI providers, and sync must be optional and explicit. [CR-001 superseding note 2026-12-28 (D-017/D-018): the authoritative database is remote (dedicated host). Core functions still work offline via a non-authoritative local cache + durable write queue that syncs when the host is reachable; the server is the sole authority. AI providers and multi-user collaboration remain optional/explicit; single-user sync is now part of the approved core design.]

•
One coherent workbench. Search, navigation, linking, templates, and automation should work across the product’s different systems.

•
Ship in usable increments. Each milestone should provide a reliable capability rather than expose unfinished modules.

•
Ask before deciding. Before implementation, resolve format compatibility, editor scope, data ownership, migration, offline behaviour, integrations, and any other material ambiguity with the owner.

One workspace, six studios

NgWorkbench is one workspace with a shared project context, not a launcher for unrelated apps. The same project, files, links, activity, and navigation should remain available as the user moves between studios. Each studio is a focused set of capabilities inside the common workspace.

Studio
Purpose
Catalogue systems
Plan
Organize goals, projects, work, schedules, and time.
Project management; tasks and workflows; calendar and time; portfolio and review.
Create
Produce the project’s written, presentation, tabular, and visual outputs.
Document editing and production; slides; spreadsheets; diagrams and whiteboards.
Research
Find, collect, organize, and cite source material.
Notes and knowledge; research library; mini browser and web capture.
Build
Work on software and creative or media deliverables.
Software development; design and media; VS Code integration.
Operate
Manage the practical work around projects.
Meetings and contacts; data analysis; automation; AI assistance; Spotify focus player.
Deliver
Review, package, export, and preserve completed work.
File and version management; reporting; delivery workflows; security and recovery.




These studios share an artifact graph. A document, slide deck, spreadsheet, web source, code repository, task, meeting, or deliverable can link to the project and to relevant items in other studios. The project lifecycle is: Idea → Brief → Research → Plan → Work → Deliverables → Review → Archive. The user should be able to move through that lifecycle without losing project context.

The workspace should provide consistent navigation, tabs, recent items, search, keyboard commands, contextual panels, and project-aware creation actions. Browser pages and Spotify controls can live in workspace panels. VS Code should be integrated as the code-editing studio, with project and task context carried between the workspace and VS Code. Do not claim that VS Code is embedded in the app window unless a supported implementation is confirmed; a coordinated VS Code window is an acceptable integration option if the user approves that experience.

Competitive ambition and parity contract

The long-term goal is for each in-app studio to be a credible professional alternative in its declared use cases, not a collection of basic feature demos. A capability counts toward competitive parity only when it works reliably in realistic workflows, supports advanced use where the reference product does, preserves user data, and passes measurable acceptance tests. A checkbox list alone does not prove parity.

For every studio, maintain a versioned competitive parity matrix. Name the reference products, user types, critical workflows, power-user workflows, supported formats, platform limits, and known differences. Classify each workflow as required for competitive release, later, intentionally excluded, or provided through an approved integration. Refresh the matrix before a major release. Do not advertise a module as market-leading or feature-complete until every required workflow passes its acceptance tests.

The end-state ambition is full professional capability across every approved studio, including advanced workflows from the named market references. Sequencing may delay a capability, but it does not remove it from the agreed end-state. Do not downgrade or exclude a capability without explicit owner approval. If an integration cannot legally or technically provide parity, document that limitation and present an approved alternative rather than implying equivalent capability.

The following references define the initial comparison baseline. They are capability examples from current official product documentation, not claims that the products are identical or that every paid or enterprise feature must be copied.

NgWorkbench area
Initial reference baseline
Minimum competitive depth to design for
Project and portfolio management
Asana and Notion
Flexible project/task views over the same records; dependencies; milestones; custom fields; reusable templates; forms and intake; cross-project portfolio and goal views; workload/capacity; automation; saved filters; status reporting; search; history; and export. Asana documents list, board, calendar, timeline and Gantt views, dependencies, portfolios, goals, workload, and workflow automation.  Notion combines documents, databases, project records, filters, backlinks, forms, automations, and integrations. 
Long-form documents
Microsoft Word desktop
Styles and templates; advanced page and section layout; headers/footers, columns, tables, images, footnotes/endnotes, citations, bibliography, captions, and table of contents; comments, tracked changes, compare/merge, and version recovery; accessible authoring; autosave and offline editing; robust print/PDF output; and high-fidelity import/export for selected formats. Word’s own feature comparison distinguishes capabilities across desktop and web, including references, revision tools, offline work, and accessibility. 
Presentations
Microsoft PowerPoint desktop
Slide masters, multiple layouts and themes; precise object positioning; charts/media; speaker notes; presenter mode with next slide, timer, and annotations; transitions/animations; slide sections and sorting; accessible output; presentation-ready export; and dependable import/export. PowerPoint documents master/layout inheritance and a presenter view with notes, timer, navigation, annotations, and zoom.  
Spreadsheets and analysis
Microsoft Excel desktop
A dependable formula and recalculation engine; large workbooks; tables, named ranges, data validation, conditional formatting, sorting/filtering, charts, PivotTables, slicers, and multi-sheet models; import, transform, combine, and refresh data; transparent errors; keyboard workflows; and format fidelity. Excel documents Power Query for connecting, shaping, combining, and loading data, and PivotTables for summarizing and comparing it.  
Knowledge and project wiki
Notion
Block-based writing; linked pages; database properties and relations; multiple views; nested filters; formulas and summaries; backlinks; templates; global search; comments/revisions; export; and project-wide links. The suite should add reliable local-first ownership and keep the original files usable outside the app. 
Whiteboards and diagrams
Miro
A responsive large canvas; sticky notes and free-form objects; connectors and diagramming; wireframes and journey maps; templates; grouping and alignment; zoom/navigation; presentation/workshop flows; export; and links to project tasks and documents. Miro describes an infinite canvas spanning diagramming, wireframing, brainstorming, journey mapping, planning, templates, and presentations. 
Product design and handoff
Figma
Components and variants; reusable styles/variables; layout constraints; prototyping; asset export; version comparison; design annotations; developer inspection; and links between design components, tickets, and code. Figma Dev Mode supports inspection, code and asset handoff, version comparison, annotations, and links to developer resources. 
Code editing
Visual Studio Code, by integration
Preserve the VS Code workflow rather than imitate only its text area: open the right repository/file; retain task context; provide navigation back to the app; and, if approved and technically supported, exchange task/status links through a VS Code bridge. The VS Code workbench brings code intelligence, extensions, debugging, tests, Git, and terminal tools into project context. 
Browser (compact workspace presentation, full-browser capability goal)
Chrome and Safari
Compete on complete browser workflows, not just web-page display: modern rendering; tab groups, search, restore, history and bookmarks; multiple profiles and private sessions; downloads; extension or equivalent add-on support with site-scoped permissions; password/autofill strategy; media, accessibility and developer tools; privacy controls; security updates; and project capture. Chrome documents tab groups, tab search, split view, download and reading workflows, plus installable extensions with permission management.  
Spotify player
Spotify’s official developer integration
Treat this as a compliant companion player, not a Spotify competitor or replacement. Use only authorized playback/control surfaces; show required Spotify attribution and metadata; request OAuth permission; retain no music content; and make unavailable/offline states clear. Spotify’s published developer policy restricts replacing its core user experience and limits music streaming through the platform to eligible Premium subscribers. Verify the current terms and app eligibility before release.  
Software design/media production
Figma and purpose-built creative tools
Split this broad area into explicit targets before promising parity: interface design, vector graphics, image editing, audio, and video are different professional disciplines. Each needs its own reference products, file formats, editing model, performance tests, colour/media handling, export pipeline, and acceptance suite.
Calendar, meetings, automation, and AI
Select named references during discovery
Define competitive workflows for scheduling, time zones, recurrence, reminders, meeting notes, action capture, rules, failure recovery, model choice, source citations, privacy controls, and user approval. Do not declare parity until the reference products and workflows are named and tested.




What a competitive release must prove

For each studio, first define the users and jobs it is meant to serve. Turn them into end-to-end tests using realistic project data. Required workflows must pass on the minimum supported Mac, including after restart and, where applicable, offline. Include keyboard access, accessibility checks, recovery, and performance tests. Test supported document and media formats with a maintained sample corpus. Record import/export differences instead of silently losing content. [CR-001 note 2026-12-28: "offline" now means host/network unreachable — core editing must continue from the local cache + outbox and reconcile on reconnect (D-018); release tests must include host-outage and sync-reconciliation scenarios.]

The competitive release bar is all agreed critical workflows pass, with no unresolved release-blocking defects. Advanced workflows may be sequenced into later milestones, but they remain part of the approved end-state and cannot be silently dropped. A release may claim parity only for the use cases whose complete matrix has passed. Measure startup, editing latency, search, large-file handling, autosave, recovery, and export against targets set before implementation.

Full project-organization and management standard

Project management is the suite’s foundation and must be competitive in its own right. It must support one coherent source of truth across tasks, milestones, dates, estimates, dependencies, notes, documents, files, decisions, risks, time, and deliverables. Views must be different ways to inspect the same records, not duplicate task lists that drift apart.

The management system’s required benchmark workflows should include project intake and setup; scope and success criteria; phases and milestone plans; task breakdown and checklists; dependencies and critical path; backlog prioritization; calendar and timeline planning; cross-project portfolio views; time estimates and actuals; capacity checks; risk and issue tracking; decision history; status reporting; workflow automation with previews and undo; project closeout; and full-text retrieval across linked content. Templates, custom fields, saved views, bulk changes, archival, restore, and exports must be included in the parity matrix. This extends the original MVP and must not be treated as an optional side panel.

Integration limits that affect the promise

“Small browser” describes the browser’s compact workspace presentation, not reduced capability. The competitive target is a full browser-grade component. Before implementation, select the browser engine and define compatibility for extensions, profiles, password handling, privacy, developer tools, and security updates. Tauri uses the system WebKit/WKWebView on macOS; WebKit updates arrive through macOS updates, and unsupported macOS versions do not receive WebKit updates. Chrome’s extension ecosystem also includes extension installation and site-specific permission controls. A standard Tauri WebView is therefore not, by itself, evidence of Chrome-level browser parity. If extension compatibility or Chromium behaviour is required, validate a suitable engine and packaging approach before committing to the current Tauri and macOS Ventura target.    

Spotify is an external service with its own licensing and developer rules. The plan’s player should remain an approved control/companion integration, not a competing music service or a clone of Spotify’s core experience. Official playback may require a qualifying Premium account, and the published developer policy restricts streaming and commercial use. Spotify’s policy also prohibits applications that mimic or replace its core experience without prior permission. This integration cannot be promised as an independent market-leading music player. Check current terms and obtain any needed approval before shipping or distributing it.  

VS Code is the requested code editor. If it is the editing engine, the suite can inherit its editor capabilities through integration and focus on project context, handoff, linking, and return navigation. If code editing must happen inside the NgWorkbench window, that is a separate technical and licensing decision. Do not quietly replace the request with a basic code-text box or claim VS Code parity from a launch shortcut alone. 

Architecture and delivery implications

The 232-item catalogue now describes a suite-scale product. Keep the project workspace, item graph, search, file ownership, permissions, backup/recovery, and integration framework in the shared platform. Build each professional studio as a distinct module with its own editor or integration boundary, data model, test corpus, performance targets, and parity matrix. Avoid making the core database the only copy of a user’s authored files.

Do not ship every studio as a shallow MVP. Deliver the project-management foundation first, then take one studio at a time through discovery, implementation, interoperability testing, accessibility, performance tuning, and parity acceptance. The platform and specialist studio releases may take multiple roadmap cycles. The owner must approve the named reference products, target workflows, and order of studios before the release plan is committed.

Feature and system catalogue

The following 232 features are candidate capabilities for the long-term product. The first 200 are the original catalogue. Items 201–232 extend it with the one-workspace suite model and the requested browser, Spotify, and VS Code integrations. Numbering is for traceability and discussion, not a promise that all features will be built.

1. App shell and workbench

1.
Unified workspace window: Provide one application shell for project navigation, content creation, and project operations.

2.
Project switcher: Move between recent, pinned, and active projects without returning to a separate dashboard.

3.
Command palette: Find and run app actions using a keyboard-first command interface.

4.
Global navigation: Offer consistent access to Home, Projects, Tasks, Calendar, Search, and recently opened content.

5.
Tabbed work area: Keep multiple project items open in tabs, with clear unsaved-change indicators.

6.
Split work area: Compare two documents, tasks, or project artifacts side by side.

7.
Hideable inspector: Show contextual properties, links, metadata, and history without taking over the main work area.

8.
Recently opened list: Reopen documents and items from any project.

9.
Pinned workspaces: Pin a project or a specific project view for quick access.

10.
Customizable navigation: Let the user reorder or hide navigation sections without changing project data.

2. Project and workspace management

1.
Project home: Show a project’s goal, status, milestones, next actions, files, and recent activity in one place.

2.
Project templates: Create reusable starting structures with folders, phases, tasks, and example content.

3.
Project types: Support categories such as School, Software, Personal, Research, and user-defined types.

4.
Guided project setup: Collect essential project details before creating its folder and workspace.

5.
Project brief: Capture scope, outcomes, constraints, stakeholders, and success criteria.

6.
Project lifecycle: Support Idea, Active, Paused, Done, and archived states with owner-approved transition rules.

7.
Project folder mapping: Let users choose where project files live and update the root location if the folder moves.

8.
Project workspace presets: Open a chosen set of project documents, views, folders, and links together.

9.
Project duplication: Create a new project from an existing structure without copying excluded or private content by accident.

10.
Project closeout: Guide the user through final deliverables, unresolved tasks, retrospective, and archive choices.

3. Document editor

1.
Rich-text document canvas: Create and edit formatted documents directly inside a project.

2.
Markdown editing: Write plain Markdown with preview and an exportable source representation.

3.
Structured blocks: Insert and reorder headings, paragraphs, lists, quotes, images, tables, and callouts.

4.
Page layout: Configure page size, orientation, margins, columns, and page breaks where paginated output is needed.

5.
Styles and themes: Apply named text and paragraph styles consistently across a document.

6.
Headers and footers: Add page numbers, document details, and repeating header or footer content.

7.
Tables in documents: Create, format, sort, and resize tables within a document.

8.
Comments and annotations: Attach review comments to selected text or document regions.

9.
Document outline: Navigate by headings and inspect document structure.

10.
Document export and import: Support agreed interoperable formats, with fidelity limits documented before implementation.

4. Document production and review

1.
Document templates: Start from approved layouts for briefs, reports, meeting notes, proposals, specifications, and retrospectives.

2.
Reusable content blocks: Insert approved text, tables, checklists, disclaimers, or project details across documents.

3.
Automatic table of contents: Generate and refresh a navigable contents section from heading styles.

4.
Footnotes and endnotes: Add numbered references and notes to long-form documents.

5.
Cross-references: Link to headings, figures, tables, tasks, milestones, and other project documents.

6.
Citations and bibliography: Store sources and generate citations using a citation style selected by the user.

7.
Track changes: Record proposed text edits and let the user accept or reject them.

8.
Document comparison: Compare two saved revisions and show additions, removals, and changed sections.

9.
Writing tools: Provide word count, reading time, spelling support, and configurable writing checks.

10.
Accessible document check: Identify missing headings, weak link labels, image alt text gaps, and contrast issues.

5. Slide and presentation editor

1.
Slide canvas: Create and edit presentations using a visual slide workspace.

2.
Slide layouts: Provide reusable layouts for title, agenda, section, content, comparison, chart, and closing slides.

3.
Themes and masters: Define colours, typography, grids, and recurring elements once for a presentation.

4.
Slide sorter: Reorder, duplicate, group, hide, and section slides from an overview.

5.
Text and shape editing: Add and precisely position text boxes, shapes, lines, icons, and images.

6.
Alignment and guides: Provide snapping, rulers, alignment guides, distribution, and position controls.

7.
Charts and data links: Insert charts from project data or a project spreadsheet and refresh their source values.

8.
Speaker notes: Write presenter notes and attach delivery reminders to each slide.

9.
Presentation mode: Present full screen with current slide, next slide, timer, and notes where supported.

10.
Presentation import and export: Support agreed slide formats and document fidelity constraints before relying on interchange.

6. Spreadsheet and tabular data editor

1.
Spreadsheet grid: Create and edit multi-sheet tables for budgets, schedules, inventories, estimates, and project data.

2.
Cell formulas: Support a documented set of formulas with clear errors and predictable recalculation.

3.
Named ranges: Give important data ranges stable names for formulas and charts.

4.
Tables and filters: Convert ranges into typed tables with sorting, filtering, and pinned headers.

5.
Cell formatting: Apply number formats, alignment, borders, conditional formats, and accessible colours.

6.
Charts: Create charts from selected data and embed them in project documents or slides.

7.
Pivot summaries: Summarize data by categories and fields when the data model supports it.

8.
CSV import and export: Inspect delimiter, encoding, and column types before importing or exporting tabular data.

9.
Spreadsheet interchange: Define and test support for agreed spreadsheet file formats, including formula and layout limitations.

10.
Data validation: Use typed columns, required fields, allowed values, and input rules to reduce data-entry errors.

7. Whiteboards, diagrams, and visual planning

1.
Project whiteboard: Arrange notes, shapes, images, and links on an open canvas.

2.
Mind maps: Create hierarchical maps for ideas, requirements, and project options.

3.
Flow diagrams: Build connected process and decision diagrams with reusable shapes.

4.
Architecture diagrams: Store software, system, or information architecture diagrams with a project.

5.
Timeline visualization: Show phases, milestones, and approved task dates in a visual schedule.

6.
Dependency map: Display blocking relationships and identify dependency chains.

7.
Diagram templates: Start common workflows and technical diagrams from reusable layouts.

8.
Canvas-to-task conversion: Turn selected visual notes or diagram nodes into linked project tasks.

9.
Exportable diagrams: Export diagrams to usable image or text-based formats where possible.

10.
Visual reference boards: Collect and annotate visual references without hiding their original files.

8. Tasks, planning, and workflows

1.
Task and subtask system: Track work with status, priority, due date, estimate, parent, checklist, and phase.

2.
List and Kanban views: Show the same task records as a list and as configurable workflow columns.

3.
Milestones and phases: Organize work into stages and dated outcomes.

4.
Task dependencies: Record blocking relationships and identify tasks that cannot yet proceed.

5.
Today view: Surface due and overdue tasks across active projects using owner-approved rules.

6.
Backlog and prioritization: Capture unplanned work and rank it using visible, configurable criteria.

7.
Saved views: Store reusable filtered project and task views.

8.
Recurring tasks: Schedule repeating work only after recurrence and missed-instance rules are agreed.

9.
Checklists and acceptance criteria: Attach completion conditions to tasks and milestones.

10.
Workflow rules: Configure approved status transitions and phase gates without hard-coding project-specific assumptions.

9. Notes, knowledge, and research

1.
Project knowledge base: Keep durable reference material separate from tasks and transient notes.

2.
Linked notes: Connect notes to related projects, tasks, files, decisions, and milestones.

3.
Research source library: Save source details, links, excerpts, tags, and project relevance.

4.
Reading notes: Record annotations and summaries against a source while preserving its citation details.

5.
Decision log: Capture decisions, dates, context, options considered, and consequences.

6.
Meeting notes: Create structured notes linked to a project, date, and follow-up tasks.

7.
Note templates: Provide approved formats for research, meetings, ideas, bugs, and retrospectives.

8.
Backlinks: Show which other project items link to a note or knowledge page.

9.
Knowledge graph: Visualize connections among project notes, documents, people, tasks, and sources.

10.
Reference checks: Identify broken links, missing source details, and unlinked project decisions.

10. Files, assets, and version history

1.
Project file browser: Navigate ordinary project folders and show their contents in context.

2.
Guided file import: Select a project destination for each imported file and resolve collisions explicitly.

3.
File metadata index: Track file name, path, type, size, and modification date without replacing the file itself.

4.
File change watcher: Detect changes made in Finder and offer clear handling for moved or missing files.

5.
File preview: Preview common file types where the operating system or a bundled renderer safely supports them.

6.
File-to-work links: Attach files to tasks, notes, milestones, documents, and project brief sections.

7.
File version snapshots: Preserve approved prior versions without silently changing the user’s original files.

8.
Duplicate and large-file review: Find likely duplicates or large files and ask before any cleanup action.

9.
Project snapshots: Create a portable archive of selected project data and files at a milestone.

10.
Safe deletion and recovery: Send files to the system Trash where appropriate and offer recovery for app-managed records.

11. Calendar, time, and focus

1.
Project calendar: Show tasks, milestones, and approved time blocks by day, week, and month.

2.
Timer by task: Start and stop time tracking from a task, project, or global app control.

3.
Manual time entries: Add or correct time records with task, project, start, end, and comment.

4.
Timer recovery: Detect an app restart or stale running timer and ask how to handle it.

5.
Weekly planner: Allocate tasks to days and compare planned work with available capacity.

6.
Time estimates and actuals: Compare effort estimates with recorded work at task and project level.

7.
Focus mode: Show one task with its relevant files, notes, and next step.

8.
Work and break timer: Offer configurable focus intervals linked to the active task.

9.
Time reports: Summarize hours by project, category, task, and date range.

10.
Calendar integration: Optionally display or export calendar events after provider, privacy, and conflict rules are approved.

12. Meetings and project communication

1.
Meeting planner: Schedule project meetings with agenda, participants, date, and linked project items.

2.
Agenda builder: Generate an agenda from selected open questions, decisions, and tasks.

3.
Meeting minutes: Capture notes and decisions in a structured, searchable format.

4.
Action-item capture: Convert meeting outcomes into linked tasks with an owner and agreed due date.

5.
Contact directory: Store project-relevant contacts locally if the owner approves this data scope.

6.
Communication log: Record important external messages or calls without requiring email to be hosted in the app.

7.
Email and message links: Link to related messages in external applications where supported, without copying content by default.

8.
Follow-up reminders: Track unanswered requests and promised follow-ups as project items.

9.
Review packets: Assemble selected project documents and questions for a review meeting.

10.
Meeting history: Search past meetings, decisions, and actions by project and date.

13. Software development workbench

1.
Repository links: Associate a local Git repository with a project without moving it.

2.
Git status panel: Show branch, changed files, and recent commits for linked repositories.

3.
Commit-to-task links: Link commits to tasks using explicit matching rules chosen by the user.

4.
Code editor integration: Open files in the app or the user's chosen external editor, based on an approved capability decision.

5.
Terminal shortcuts: Open a project directory in the user's configured terminal.

6.
Development commands: Store reviewed commands for build, test, and run, with clear execution consent and output handling.

7.
Issue and bug tracker: Record bugs with reproduction steps, severity, environment, and linked tasks.

8.
Release tracker: Track versions, changes, known issues, and release checks.

9.
Code snippets: Store searchable project snippets with language and source context.

10.
Development environment notes: Document setup requirements, dependencies, and repeatable local workflows.

14. Design, media, and creative production

1.
Creative brief: Capture audience, goal, constraints, format, references, and delivery requirements.

2.
Asset library: Catalog images, audio, video, fonts, and design files by project and usage.

3.
Image annotation: Add notes and review marks linked to an image without altering the original.

4.
Media review: Record time-coded comments on audio or video where supported.

5.
Storyboard editor: Sequence frames or scenes and connect them to scripts, assets, and tasks.

6.
Script and shot list: Plan scenes, shots, dialogue, and production requirements in linked project documents.

7.
Design review checklist: Check agreed export sizes, formats, contrast, and delivery requirements.

8.
Export presets: Save approved project output settings for common image, audio, video, and document formats.

9.
Creative version tracking: Keep versions and review status visible without overwriting source assets.

10.
Production handoff: Bundle approved deliverables, source references, and notes for a project's next production stage.

15. Data collection and analysis

1.
Structured project datasets: Store project-specific tables with field types and validation rules.

2.
Survey and form builder: Create local forms to collect project research or evaluation data.

3.
Data import review: Preview columns, encoding, missing values, and type conversions before importing.

4.
Analysis notebooks: Keep reproducible analysis notes, formulas, code, and resulting charts with the project.

5.
Metric definitions: Document what each project metric means, how it is calculated, and its source.

6.
Data quality checks: Flag missing, duplicate, invalid, or inconsistent values using user-approved rules.

7.
Charts and dashboards: Visualize approved project datasets and progress measures.

8.
Analysis exports: Export selected datasets and charts into agreed formats for reports and presentations.

9.
Source-to-result links: Connect outputs to the source data and method used to create them.

10.
Reproducibility record: Record data version, method, date, and software details for repeatable analysis.

16. Portfolio, reporting, and review

1.
Portfolio dashboard: Show status, deadlines, workload, and progress across selected projects.

2.
Project health rules: Flag late, stalled, blocked, or inactive projects using transparent criteria.

3.
Progress reports: Produce reports from task, milestone, time, and delivery data.

4.
Weekly review: Guide the user through project status, next actions, risks, and overdue work.

5.
Retrospective: Record outcomes, lessons, estimates, and proposed template changes at project closeout.

6.
Estimate learning: Compare estimates with actual time and show patterns without silently changing future estimates.

7.
Capacity planning: Compare planned effort with available hours and highlight overcommitment.

8.
Schedule impact preview: Preview date shifts to affected milestones and tasks before applying a change.

9.
Goal tracking: Link measurable outcomes to projects, milestones, and evidence.

10.
Portfolio export: Export a selected portfolio summary without exposing unrelated project content.

17. Automation and rules

1.
Event-action rules: Build rules such as “when a milestone becomes overdue, flag the project”.

2.
Automation library: Save and reuse reviewed automation rules across projects.

3.
Rule preview: Show which items a rule would affect before it runs.

4.
Manual approval steps: Require confirmation before rules move, rename, delete, or publish project content.

5.
Scheduled local actions: Run approved reminders and maintenance actions while the app is available.

6.
File organization suggestions: Suggest a destination for new project files without moving them without approval.

7.
Task rollover: Offer configurable handling for unfinished daily and weekly tasks.

8.
Template improvement proposals: Suggest template updates from a retrospective without applying them automatically.

9.
Automation history: Show when a rule ran, what it changed, and how to undo eligible changes.

10.
Automation safeguards: Detect loops, conflicting rules, and excessive repeated actions before activation.

18. AI assistance

1.
Optional AI provider settings: Let the owner explicitly configure a provider and credentials, while keeping AI disabled by default until configured.

2.
Project-aware drafting: Draft a document or outline from selected project material with explicit source selection.

3.
Task breakdown: Suggest tasks and milestones from a brief, requiring user review before adding them.

4.
Research synthesis: Summarize selected sources while retaining source links and distinctions between quotation and generated text.

5.
Document editing suggestions: Offer rewrites, outlines, and checks without overwriting the original content.

6.
Presentation outline assistant: Propose a slide sequence from an approved brief or document.

7.
Project status summary: Draft a status report from selected project records and cite the records used.

8.
Local search assistant: Find relevant project items and explain the matches without sending content externally.

9.
AI data boundary controls: Let the user review exactly what content would be sent to an external provider.

10.
AI audit trail: Record the provider, input scope, output, and user-approved action when AI changes project content.

19. Integrations and interoperability

1.
Document format support: Define supported import and export formats, fidelity targets, and known limitations for each editor.

2.
Calendar import and export: Exchange events through agreed local file formats or approved provider integrations.

3.
File-system integration: Open project folders and files in Finder and configured external applications.

4.
External link registry: Store and validate web links associated with a project.

5.
Clipboard workflows: Copy and paste text, tables, images, and structured content predictably between app areas.

6.
Import wizard: Preview an external project archive and let the user map its content before importing.

7.
Export wizard: Select project records and files for a portable export with a clear manifest.

8.
Application shortcuts: Allow approved external applications and commands to be opened from a project.

9.
Integration permissions: Request only the access needed for an integration and show what data it can access.

10.
Interoperability tests: Maintain sample files and tests for supported import/export formats.

20. Security, reliability, accessibility, and operations

1.
Automatic database backups: Create dated backups using an owner-approved schedule and retention policy.

2.
Restore validation: Verify a backup and show its contents and date before restoring it.

3.
Undo and trash: Provide defined recovery windows and avoid permanent deletion without explicit approval.

4.
Database migrations: Version schema changes and protect existing project data during upgrades.

5.
Offline operation: Keep core project, editing, search, and planning functions available without a network connection. [CR-001 note 2026-12-28 (D-018): satisfied via non-authoritative local cache + durable outbox; writes queue while the host is unreachable and sync on reconnect; conflicts are journaled for owner review, never silently resolved.]

6.
Privacy controls: Make data location, external connections, AI use, and telemetry status visible and configurable.

7.
Keyboard accessibility: Support keyboard navigation, shortcuts, visible focus, and meaningful screen-reader labels.

8.
Accessibility review: Test contrast, text scaling, motion preferences, focus order, and editor accessibility.

9.
Performance and recovery: Define startup, search, autosave, file-watching, crash-recovery, and large-project targets.

10.
Install, update, and support diagnostics: Provide a documented installation path, version information, and privacy-safe diagnostic reports.

21. One-workspace integrations and suite layer

1.
Integrated mini browser: Provide a compact browser panel inside the project workspace for researching and opening web pages without leaving the app.

2.
Browser tabs and navigation: Support tabs, back and forward, reload, address/search entry, and opening a page in the system browser.

3.
Save to project: Save a page link, title, capture date, and selected notes directly into the active project.

4.
Project bookmarks and reading list: Organize saved web pages by project, folder, tag, and reading status.

5.
Web clipping: Capture a user-selected excerpt with its source URL and date, preserving the distinction between the source and user notes.

6.
Browser privacy controls: Make site permissions, stored session data, and browser-data clearing visible and controllable.

7.
Download handling: Ask where browser downloads belong and offer to file them into the active project.

8.
Integrated Spotify player: Provide a compact music player panel within the workspace, rather than rebuilding Spotify’s music service.

9.
Spotify playback controls: Connect an approved Spotify account and expose the playback controls permitted by the selected official integration method.

10.
Project focus music: Let the user keep the player available while working and optionally associate a playlist or listening preference with a project or focus session.

11.
VS Code project launch: Open the linked repository, project folder, or selected code file in VS Code from the project workspace.

12.
VS Code task context: Carry a task or issue reference into the VS Code workflow so the user can return to the relevant work item.

13.
VS Code workspace handoff: Reopen the correct project and file from NgWorkbench without requiring the user to search for its location.

14.
Optional VS Code bridge: Consider a VS Code extension or other supported bridge for exchanging approved task, repository, and navigation context.

15.
VS Code integration status: Show whether VS Code is installed, available, and connected to the selected project, with a clear fallback when it is not.

16.
Context-preserving tool panels: Keep the active project identifiable when switching between the browser, Spotify player, editors, and project views.

17.
Unified create/open actions: Create or open an artifact from its project context and link it back to the project automatically.

18.
Cross-studio recent activity: Show recently edited or visited project items from all studios in one place.

19.
Cross-studio item links: Link browser sources, code files, tasks, documents, slides, data, and deliverables using stable app-level references.

20.
Workspace layouts: Save approved arrangements of project tabs, panels, and studio views for different kinds of work.

21.
Unified project lifecycle: Connect a project’s brief, research, plan, active work, outputs, reviews, and archive state.

22.
Project artifact graph: Navigate the relationships among the project’s people, sources, tasks, files, decisions, and deliverables.

23.
Cross-project command center: Search and act across selected projects without losing the ability to return to each project’s context.

24.
Delivery center: Assemble selected artifacts, documents, and files into a reviewed project handoff or release package.

25.
No-code project configuration: Let the owner define approved project fields, forms, checklists, and workflow stages without writing code.

26.
Extensible module framework: Allow future studios and integrations to be added without making the core workspace depend on them.

27.
Integration permission center: Show which connected tools can access which projects or data and let the owner revoke access.

28.
Optional device sync: Consider encrypted synchronization between the owner’s devices, with offline changes and conflict handling defined first.

29.
Optional collaboration layer: Consider shared projects and review links as a separate capability that does not change the single-user local-first default.

30.
Integration failure handling: Keep project work usable when Spotify, VS Code, a browser service, or another integration is unavailable.

31.
External-tool preferences: Let the owner choose supported browser and editor behaviours without making external apps mandatory for unrelated work.

32.
Workspace-level privacy and activity controls: Let the owner inspect and manage browser data, integration access, external connections, and cross-studio activity.

Suggested delivery sequence

The catalogue is too large to build as one release. Replace the original five-phase roadmap only after the owner approves the expanded product scope. A practical sequence is:

Stage 0 — Product decisions and architecture

Confirm the product name, target operating systems and versions, file-format priorities, editor strategy, supported project sizes, data locations, backup rules, offline requirements, licensing constraints, and whether any paid or external services are permitted. Decide whether the app embeds its own editors, integrates existing applications, or supports both for documents, slides, spreadsheets, and code. Establish modular boundaries and a requirements-to-tests traceability plan.

Stage 1 — Reliable project workbench

Deliver the application shell, project and folder model, guided project setup, templates, dashboard, and a complete professional project-management system, plus the local database, file registry, global navigation, and backup foundations. Do not ship a thin task list and call it competitive: complete the approved Asana-class project/portfolio parity workflows, including cross-project views, dependencies, capacity, reporting, custom fields, templates, automation, recovery, and linked project artifacts.

Stage 2 — Knowledge and document creation

Deliver notes and the complete agreed document-editor scope, including professional long-document layout, references, review tools, accessibility, keyboard workflows, autosave/recovery, and the agreed file-format compatibility target. Pass the Word-class parity matrix before describing the editor as a market-leading or full-capability alternative. Do not ship a basic editor as the final document studio.

Stage 3 — Presentations and visual thinking

Deliver the complete agreed presentation workflow and then the whiteboard/diagram studio. The presentation parity matrix must cover masters, layouts, themes, object editing, charts/media, notes, presenter workflow, motion, accessibility, and file interchange. The visual-canvas matrix must cover the approved Miro/Figma-class workflows. Pass these matrices before calling either studio complete.

Stage 4 — Data, schedules, and project insight

Deliver the agreed Excel-class spreadsheet and analysis capability, then calendar views, time tracking, portfolio reporting, capacity planning, and schedule impact previews. Formula behaviour, calculation accuracy, import/transform, PivotTables, charts, large-workbook performance, and format round trips must pass the parity matrix. Validate calculations for reproducibility.

Stage 5 — Project-specific workbenches

Add software development, creative production, research, and media workbenches as separate modules. Each must have a named specialist reference and a full-capability acceptance matrix for its declared use cases. The VS Code integration must preserve the editor’s real development workflow; every creative discipline must be scoped and benchmarked separately. Each module should reuse the project, search, file, task, and backup foundations rather than create a separate data silo.

Stage 6 — Integrations and automation

Add the full-capability browser, Spotify player, and VS Code connection as distinct integrations after permission scopes, failure handling, and data boundaries are defined. Browser release requires its own engine, compatibility, extension, profile, privacy, and security-update parity tests. Spotify remains a policy-compliant music companion, not a competing Spotify product. VS Code must support the agreed full development workflow. Keep core project work available when an integration is disconnected. Confirm whether VS Code should open as a coordinated companion window or use another supported embedding approach; do not promise embedded VS Code without validating feasibility, licensing, security, and the target macOS version.

Stage 7 — Optional AI and advanced assistance

Add AI only after the owner approves providers, data boundaries, costs, and privacy behaviour. Require review before AI-generated content changes project records. Keep manual workflows fully usable without AI.

Stage 8 — Stabilization and supported release

Test upgrades, recovery, large projects, accessibility, offline use, file-format round trips, browser security updates, and performance on the declared minimum hardware and macOS version. Document supported formats, parity results, and limitations. Release a studio as competitive only when its required professional workflows pass its parity matrix and it has no unresolved release-blocking defects. Do not let the suite’s brand promise exceed the capability of its weakest claimed studio. [CR-001 note 2026-12-28: stabilization must also pass host-outage editing + sync-reconciliation tests, server/client version-negotiation tests, backup restore drills, and the security/health checks in docs/SERVER-OPERATIONS.md (D-017…D-020).]

Decisions to resolve before committing the implementation roadmap

The owner should answer these questions before the feature catalogue becomes a committed engineering plan:

1.
Official product name — RESOLVED by owner on 2026-12-28: NgWorkbench. (The plan previously used NGSGprojectPad and GSGprojectPad.)

2.
Does “work on all my projects directly from this app” mean native editors for documents, slides, and spreadsheets, or a mix of embedded editors and external-app integration?

3.
Which file formats are mandatory for documents, presentations, and spreadsheets? How much import/export fidelity is required?

4.
Is macOS Ventura on Intel still the required launch target, even if that limits editor libraries, packaging, performance, or format compatibility?

5.
Must the app remain fully local-first and single-user, or should cloud sync and collaboration be considered as optional future systems? — PARTIALLY RESOLVED by owner via CR-001 (2026-12-28, D-017…D-020): single-user retained; the authoritative database is hosted on a dedicated Linux laptop reached over an approved private network + Tailscale; offline editing with queued sync is approved core behaviour (D-018). Multi-user collaboration and public cloud sync remain OPEN optional future systems.

6.
Are external services, paid services, user-provided API keys, telemetry, and AI providers allowed? Which must remain strictly optional?

7.
Which work areas matter most after project management: documents, presentations, spreadsheets, research, coding, creative production, or another domain?

8.
What is the acceptable boundary between building functionality and opening an existing app, editor, or terminal?

9.
What file formats and data must remain usable without NgWorkbench, and what guarantees are expected for long-term portability?

10.
What scale should the first supported release handle: number of projects, files, document size, and database size?

11.
Should the existing MVP remain a deliverable before the broader systems begin, or should development be re-planned around the expanded vision from the start?

12.
Which features should be explicitly excluded, even if they appear in this catalogue?

13.
Should the mini browser use a separate, restricted browser profile, share any browser session data, or never retain sessions? Which site permissions and downloads should it support?

14.
What Spotify experience is expected: playback control for an existing Spotify session, account connection, playlist selection, or another supported model? What should happen when Spotify is offline or unavailable?

15.
Should VS Code open in a coordinated separate window, or is an in-app editing surface essential? Is a VS Code extension acceptable for passing project and task context?

16.
Should Spotify and browser functionality work only when their external services are available, while all other project functions remain offline?

17.
Does “one workspace” mean a single app window for all editing, or a unified project environment that can hand off code editing to a companion VS Code window?

18.
Which of the six studios should be delivered first after the reliable project-workbench foundation?

Scope and completion rule

Treat the 232 entries as a structured suite backlog. They are not all first-release requirements, but every area marketed as part of the completed suite must meet its agreed competitive parity bar. For each system, define its user stories, named benchmarks, data model, supported formats, dependencies, permissions, risks, tests, performance targets, and acceptance criteria before implementation. Build and test one approved milestone at a time. Ask about any material ambiguity rather than silently deciding it. Do not claim the product is a complete “project work suite” or a market-leading alternative in a studio until the relevant parity matrix and acceptance tests pass.

Authoritative data host (CR-001, added 2026-12-28)

By owner change request CR-001 and decisions D-017…D-020 (docs/DECISIONS.md, ADR-001), the authoritative shared database is hosted on a dedicated Lenovo ThinkPad (Intel i5-3230M, 4 GB RAM, 224 GB SSD) running a supported Linux distribution (distro choice pending, O-12), serving only this app's data service and minimal approved companions. The desktop client runs on approved user devices (currently only the Ventura Intel Mac) and never opens the authoritative database file directly; all access goes through an authenticated application API over an approved private network extended by Tailscale (WireGuard overlay, no public ports/listeners/DNS). The client keeps a non-authoritative SQLCipher-encrypted local cache plus a durable write queue: core editing continues while the host is unreachable and reconciles on reconnect, with conflicts journaled for owner review (D-018). Project files remain ordinary user-owned folders local to the client, with backup copies pushed to the host; the database stores metadata and relative references only. Both the server database and the client cache are SQLCipher-encrypted (D-013 re-scoped). The host is treated as an unreliable server: health checks, monitoring, backup retention, restore drills, and an operational runbook are required (docs/SERVER-OPERATIONS.md). Phase prompts affected by this change are superseded by docs/PHASE-SEQUENCE.md. Open items: Linux distro + install approval (O-12); secondary backup destination, DB backup retention, restore-drill cadence (O-13); SQLCipher key management for both stores (O-09); build verifications (O-10 client, O-11 server). No machine configuration, network exposure, credential creation, or deployment is authorized by this plan section — each requires separate explicit owner approval. [Update 2026-12-28 15:00 — owner action D decisions (owner message), registered in docs/DECISIONS.md: D-021 SQLite pin corrected to ≥ 3.54.0 (rusqlite 0.41 / libsqlite3-sys 0.41.0 bundled-sqlcipher → SQLCipher 4.21.0 / SQLite 3.54.1; RUSTSEC-2026-0459/CVE-2026-119375; community sqlcipher-src provenance accepted); D-022 distro CONFIRMED Debian 13 trixie minimal (install approval still separate); D-023 server stack Rust + axum + rusqlite 0.41, TCP 8790 tailnet-only; D-024 secondary encrypted DB-backup copy on the Mac, DB retention daily keep 14 + weekly keep 8, monthly restore drill (O-13 resolved); D-025 two-key approach (server 0600 key file + LUKS, client Keychain; details before DB implementation); D-026 LUKS full-disk encryption at install; D-027 remaining Phase 1 proposals approved + Phase 2 started. Install and all machine/network/credential actions remain separately gated.] [Update 2026-12-28 17:28 — D-028 (owner approved): rusqlite version CORRECTED 0.41 → 0.44.0 for client (D-021) and server (D-023). Phase 2 O-10 build verification empirically proved rusqlite 0.41.1 bundles SQLite 3.53.4 (below the ≥3.54.0 pin) via libsqlite3-sys 0.39.1 → sqlcipher-src 419.0.6; the approved libsqlite3-sys 0.41.0 / sqlcipher-src =421.0.0 / SQLCipher 4.21.0 / SQLite 3.54.1 chain requires rusqlite 0.44.0. Verified on macOS 13.7.8 Intel CLT: runtime sqlite_version()=3.54.1, cipher_version="4.21.0 community", CommonCrypto/SecurityFramework backend (no Homebrew/OpenSSL), FTS5 + SQLCipher encrypt/wrong-key rejection pass; cargo test 8/8, vitest 10/10, tsc+vite build ok, tauri dev launched without error. The ≥3.54.0 security floor and community provenance are unchanged; only the rusqlite crate version label is corrected. O-10 client VERIFIED; O-11 Linux server build still open at S2. Phase 2 scaffold complete; acceptance gate pending owner.] [Update 2026-12-29 — D-038 (owner decision): **the hosted model above is SUPERSEDED in full before execution.** NgWorkbench relocalizes to a fully local single-machine app on the Mac: the existing local SQLCipher cache becomes the sole authoritative database, project files remain local user folders, backups are manual encrypted local exports. No ThinkPad host, Tailscale, API service, or sync/conflict machinery (S1 install approved as D-037 then cancelled pre-execution by D-038). Client Phases 0–6 were completed and accepted under the former architecture (D-036); code reshaping to the local-only model follows docs/RELOCALIZATION-PLAN.md pending separate owner approval. No machine actions were taken under CR-001.]

References

[1] Asana Project Management Features
[2] Notion Product Features
[3] Word Features Comparison: Word for the Web vs Desktop
[4] What Is a Slide Master in PowerPoint
[5] Use Presenter View in PowerPoint
[6] Learn to Use Power Query and Power Pivot in Excel
[7] Create a PivotTable to Analyze Worksheet Data
[8] Miro Features
[9] Guide to Dev Mode in Figma
[10] Visual Studio Code Core Editor Features
[11] Manage Tabs in Chrome
[12] WKWebView
[13] WKWebView Website Data Store
[14] Building a Spotify Player Inside a Web App
[15] Spotify Developer Policy
[16] Install and Manage Extensions in Chrome
[17] Tauri Webview Versions