pub mod commands;
pub mod error;
pub mod state;

use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = AppState::initialize()
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::vault::vault_get_state,
            commands::vault::vault_load_sample_engineering_vault,
            commands::vault::vault_save_master_resume,
            commands::vault::vault_save_master_resume_yaml,
            commands::vault::vault_save_user_bio,
            commands::vault::vault_upsert_reference_doc,
            commands::vault::vault_delete_reference_doc,
            commands::vault::vault_import_reference_file,
            commands::vault::vault_import_master_resume_draft,
            commands::vault::vault_ai_extract,
            commands::vault::vault_ai_finalize,
            commands::vault::vault_preview_master_pdf,
            commands::vault::export_vault_backup_cmd,
            commands::vault::import_vault_backup_cmd,
            commands::settings::settings_get_full,
            commands::settings::settings_save_full,
            commands::settings::settings_save_secret,
            commands::settings::settings_clear_secret,
            commands::settings::detect_providers,
            commands::settings::provider_list_models,
            commands::settings::provider_test_live,
            commands::settings::pdf_compile_sample_preview,
            commands::workspace::workspace_run_auto,
            commands::workspace::workspace_run_qa_pass1,
            commands::workspace::workspace_run_qa_pass2,
            commands::workspace::workspace_run_review,
            commands::workspace::workspace_export_pdfs_override,
            commands::history::search_applications,
            commands::history::get_application_detail,
            commands::history::update_application_status,
            commands::history::update_application_notes,
            commands::history::delete_application,
            commands::system::open_output_folder,
            commands::system::open_folder,
            commands::system::open_file_in_system,
            commands::system::copy_to_clipboard,
            commands::system::get_last_llm_error_log,
            commands::system::open_last_llm_error_log,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ResumeForge Tauri application");
}
