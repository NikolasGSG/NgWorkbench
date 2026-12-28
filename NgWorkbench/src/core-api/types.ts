/// Wire types mirrored from the Rust core (serde). Keep in sync with
/// src-tauri/src/commands/mod.rs.
export interface AppInfo {
  name: string;
  version: string;
  protocol_version: number;
  schema_version: number;
}