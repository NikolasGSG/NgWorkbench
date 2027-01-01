//! Core layer boundaries (P-02 / D-027). Commands call services, services call
//! repositories; domain logic stays pure. Only persistence is implemented in
//! Phase 2; the remaining modules are declared boundaries filled in Phases 3-6.

pub mod persistence;
/// SQLCipher key generation, Keychain storage, and rotation (O-09 / D-030).
pub mod keys;

/// Pure domain entities and rules (Phase 3).
pub mod domain;
/// Pure calendar-date helpers (shared by reports and recurrence).
pub mod civil;
/// Pure recurring-task rules: next occurrence, spawn (Stage A).
pub mod recurrence;
/// Plan studio rules/automation engine: pure types, validation, safeguards,
/// gates, matching and planning (Stage A).
pub mod rules;
/// Rules/automation service: rule/proposal/run persistence and the atomic
/// task flows that fire rules (Stage A).
pub mod automation;
/// Pure critical-path scheduling analysis and schedule impact preview (Stage A).
pub mod schedule;
/// Pure time-report aggregation: estimates vs actuals, weekly summaries (Stage A).
pub mod reports;
/// Time-tracking service: timer creation with project-scope validation and
/// project time reports (Stage A).
pub mod reporting;
/// Pure project health rules: late, blocked, stalled, inactive (Stage A).
pub mod health;
/// Portfolio health service over all live projects (Stage A).
pub mod portfolio;
/// Pure Create studio container rules: kinds, starters, slugs, templates (Stage B).
pub mod containers;
/// Create studio service: file-backed containers, templates, export, open (Stage B).
pub mod create_studio;
/// Create studio library service: recents, pins, and the library listing (E8).
pub mod editor_library;
/// Cross-container search service: encrypted FTS5 index refresh and query (E9).
pub mod container_search;
/// Pure Research studio rules: slugs/paths, templates, validation, search (Stage C).
pub mod research;
/// Research studio service: file-backed notes, sources, tags, checks, drafts (Stage C).
pub mod research_studio;
/// Artifact-link edge graph (Phase 3).
pub mod graph;
/// Entity SQL repositories + outbox-enqueue-in-transaction (Phase 3).
pub mod repositories;
/// Project-folder filesystem service: scan/rescan/relocate/import/Trash (Phase 5, D-034).
pub mod files;
/// FTS5 search index and queries (Phase 5, D-034/O-08).
pub mod search;
/// Per-editor settings rules: typed defaults, ranges, validation (E2).
pub mod editor_settings;
/// Key/value settings store: settings table access for editor settings (E2).
pub mod settings;
/// App-data editor storage: drafts, snapshots, backups (E3/E4).
pub mod editor_store;
/// Pure editor storage planning: snapshot/backup names, caps, pruning (E4).
pub mod editor_plan;
/// Editor save workspace: the sole owner of container file save paths (E4).
pub mod editor_workspace;
/// Typed event broadcast to the frontend (Phase 3).
pub mod events {}
/// External integration port registry — interfaces only, no implementations (Phase 5).
pub mod integrations;
/// Client cache export/validate/restore and restore guard (Phase 5).
pub mod backup;
/// Per-window session persistence and cross-window lookup (Phase 4, D-032).
pub mod workspace;
/// Pure Build studio rules: Git parsing, dev-command tokenizing, records (Stage D).
pub mod build;
/// Build studio service: repos, Git/VS Code subprocesses, dev commands (Stage D).
pub mod build_service;
/// Build studio AI chat service: Keychain key, reqwest proxy, Stage E audit (BN-9).
pub mod build_ai;
/// Build studio debounced filesystem watcher for linked repos (BI-2).
pub mod build_watch;
/// Build Studio stdio JSON-RPC language-server client (BI-4).
pub mod build_lsp;