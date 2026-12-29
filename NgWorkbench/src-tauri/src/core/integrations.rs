//! Integration port registry (ARCHITECTURE §10, P-11): typed status surface
//! for browser/Spotify/VS Code. Interfaces only in this milestone — every
//! port starts disconnected, no network calls are made, no external apps
//! are launched, and no web pages are loaded. Connect/disconnect remain
//! future explicit user actions gated by O-05/O-06/O-07.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PortInfo {
    pub id: String,
    pub display_name: String,
    /// P-11 status model: unavailable | disconnected | connected | error.
    pub status: String,
    pub permission_scope: String,
    pub capabilities: Vec<String>,
    pub last_error: Option<String>,
}

fn port(
    id: &str,
    display_name: &str,
    permission_scope: &str,
    capabilities: &[&str],
) -> PortInfo {
    PortInfo {
        id: id.to_string(),
        display_name: display_name.to_string(),
        status: "disconnected".to_string(),
        permission_scope: permission_scope.to_string(),
        capabilities: capabilities.iter().map(|c| c.to_string()).collect(),
        last_error: None,
    }
}

pub fn list_ports() -> Vec<PortInfo> {
    vec![
        port(
            "browser",
            "Browser",
            "Workspace panel only; engine undecided (O-05)",
            &["navigate", "capture to project", "download handling"],
        ),
        port(
            "spotify",
            "Spotify",
            "Companion controls only; OAuth/Premium eligibility unverified (O-06)",
            &["play", "pause", "skip", "volume", "now playing"],
        ),
        port(
            "vscode",
            "VS Code",
            "Coordinated window handoff; no embedding claim (O-07)",
            &["open repository/folder/file", "availability detection"],
        ),
    ]
}
