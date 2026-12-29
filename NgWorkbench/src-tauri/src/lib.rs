mod commands;
pub mod core;
pub mod error;
pub mod window;

pub use error::{AppError, AppResult, ErrorKind};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(commands::DbState::default())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::open_workspace_window,
            commands::new_workspace_window,
            commands::list_windows,
            commands::create_project,
            commands::list_projects,
            commands::get_project,
            commands::delete_project,
            commands::create_task,
            commands::list_tasks,
            commands::get_task,
            commands::create_note,
            commands::list_notes,
            commands::get_note,
            commands::create_link,
            commands::list_outgoing,
            commands::list_backlinks,
            commands::list_broken_links,
            commands::sync_status,
            commands::list_conflicts,
            commands::save_window_session,
            commands::load_window_session,
            commands::focus_artifact,
            commands::open_artifact_in_new_window,
            commands::rescan_project,
            commands::relocate_project,
            commands::import_file,
            commands::list_files,
            commands::trash_file,
            commands::queue_file_backup,
            commands::list_file_backup_queue,
            commands::rebuild_search_index,
            commands::search_queries,
            commands::export_cache_backup,
            commands::validate_cache_backup,
            commands::restore_cache_backup,
            commands::list_deleted_projects,
            commands::restore_project,
            commands::list_integration_ports
        ])
        .run(tauri::generate_context!())
        .expect("error while running NgWorkbench");
}