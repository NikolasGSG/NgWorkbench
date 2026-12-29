//! Core layer boundaries (P-02 / D-027). Commands call services, services call
//! repositories; domain logic stays pure. Only persistence is implemented in
//! Phase 2; the remaining modules are declared boundaries filled in Phases 3-6.

pub mod persistence;
/// SQLCipher key generation, Keychain storage, and rotation (O-09 / D-030).
pub mod keys;

/// Pure domain entities and rules (Phase 3).
pub mod domain;
/// Artifact-link edge graph (Phase 3).
pub mod graph;
/// Entity SQL repositories + outbox-enqueue-in-transaction (Phase 3).
pub mod repositories;
/// File-backed Markdown notes and project-folder IO (Phase 3).
pub mod files {}
/// FTS5 search indexing and queries (Phase 3).
pub mod search {}
/// Key/value settings store (Phase 3).
pub mod settings {}
/// Typed event broadcast to the frontend (Phase 3).
pub mod events {}
/// External integration ports (Phase 5).
pub mod integrations {}
/// DB backup retention and restore drills (Phase 4, D-024).
pub mod backup {}
/// Offline cache, outbox, and conflict journal (Phase 3, D-018).
pub mod sync;