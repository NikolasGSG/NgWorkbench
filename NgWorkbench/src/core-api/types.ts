/// Wire types mirrored from the Rust core (serde). Keep in sync with
/// src-tauri/src/commands/mod.rs and src-tauri/src/core/{domain,sync}.rs.
export interface AppInfo {
  name: string;
  version: string;
  protocol_version: number;
  schema_version: number;
}

export type TaskStatus = 'todo' | 'in_progress' | 'done' | 'cancelled';
export type Priority = 'low' | 'medium' | 'high' | 'urgent';

export interface Project {
  id: string;
  name: string;
  root_path: string;
  description: string;
  position: number;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface Task {
  id: string;
  project_id: string;
  parent_task_id: string | null;
  title: string;
  status: TaskStatus;
  priority: Priority;
  estimate_minutes: number | null;
  position: number;
  start_date: number | null;
  due_date: number | null;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface Note {
  id: string;
  project_id: string;
  title: string;
  relative_path: string;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface ArtifactLink {
  id: string;
  source_id: string;
  source_type: string;
  target_id: string;
  target_type: string;
  relation: string;
  created_at: number;
  deleted_at: number | null;
  revision: number;
}

export interface Op {
  op_id: string;
  entity_id: string;
  entity_type: string;
  base_revision: number;
  payload: unknown;
  client_ts: number;
}

export interface Handshake {
  protocol_version: number;
  schema_version: number;
  compatible: boolean;
}

export interface PushReport {
  synced: number;
  conflicts: number;
}