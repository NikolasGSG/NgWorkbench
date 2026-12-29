use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::error::AppResult;
use crate::window;

#[derive(Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub protocol_version: u32,
    pub schema_version: u32,
}

#[tauri::command]
pub fn app_info() -> AppResult<AppInfo> {
    Ok(AppInfo {
        name: "NgWorkbench".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        protocol_version: crate::core::sync::PROTOCOL_VERSION,
        schema_version: crate::core::persistence::LATEST_SCHEMA_VERSION,
    })
}

#[tauri::command]
pub fn open_workspace_window(app: AppHandle, label: String) -> AppResult<String> {
    window::create_workspace_window(&app, &label)?;
    Ok(label)
}

#[tauri::command]
pub fn list_windows(app: AppHandle) -> AppResult<Vec<String>> {
    Ok(app.webview_windows().keys().cloned().collect())
}