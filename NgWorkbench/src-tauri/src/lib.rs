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
            commands::list_all_tasks,
            commands::get_task,
            commands::set_task_status,
            commands::create_time_entry,
            commands::stop_time_entry,
            commands::list_time_entries,
            commands::list_time_entries_for_task,
            commands::create_decision,
            commands::list_decisions,
            commands::create_rule,
            commands::list_rules,
            commands::get_rule,
            commands::set_rule_enabled,
            commands::delete_rule,
            commands::preview_rule,
            commands::run_rule,
            commands::list_pending_rule_proposals,
            commands::approve_rule_proposal,
            commands::reject_rule_proposal,
            commands::list_rule_runs,
            commands::create_note,
            commands::list_notes,
            commands::get_note,
            commands::create_milestone,
            commands::list_milestones,
            commands::get_milestone,
            commands::delete_milestone,
            commands::create_phase,
            commands::list_phases,
            commands::get_phase,
            commands::delete_phase,
            commands::create_task_dependency,
            commands::list_task_dependencies,
            commands::delete_task_dependency,
            commands::create_link,
            commands::list_outgoing,
            commands::list_backlinks,
            commands::list_broken_links,
            commands::save_window_session,
            commands::load_window_session,
            commands::focus_artifact,
            commands::open_artifact_in_new_window,
            commands::rescan_project,
            commands::relocate_project,
            commands::import_file,
            commands::list_files,
            commands::trash_file,
            commands::rebuild_search_index,
            commands::search_queries,
            commands::export_cache_backup,
            commands::validate_cache_backup,
            commands::restore_cache_backup,
            commands::list_deleted_projects,
            commands::restore_project,
            commands::list_integration_ports,
            commands::create_saved_view,
            commands::list_saved_views,
            commands::get_saved_view,
            commands::delete_saved_view,
            commands::get_critical_path,
            commands::preview_schedule_impact
        ])
        .run(tauri::generate_context!())
        .expect("error while running NgWorkbench");
}