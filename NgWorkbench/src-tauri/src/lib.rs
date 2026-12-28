mod commands;
pub mod core;
pub mod error;
pub mod window;

pub use error::{AppError, AppResult, ErrorKind};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::open_workspace_window,
            commands::list_windows
        ])
        .run(tauri::generate_context!())
        .expect("error while running NgWorkbench");
}