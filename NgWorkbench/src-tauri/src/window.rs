use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::{AppError, AppResult, ErrorKind};

/// Pure validation for a workspace window label (unit-tested).
pub fn validate_label(label: &str) -> AppResult<()> {
    if label.trim().is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "window label must not be empty",
        ));
    }
    Ok(())
}

/// Create a workspace window, or focus it if the label already exists.
/// Tauri builder glue; the testable rule is validate_label above.
pub fn create_workspace_window(app: &AppHandle, label: &str) -> AppResult<()> {
    validate_label(label)?;
    if let Some(window) = app.get_webview_window(label) {
        window
            .set_focus()
            .map_err(|e| AppError::new(ErrorKind::Io, e.to_string()))?;
        return Ok(());
    }
    WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(format!("NgWorkbench — {label}"))
        .inner_size(1280.0, 800.0)
        .build()
        .map_err(|e| AppError::new(ErrorKind::Io, e.to_string()))?;
    Ok(())
}