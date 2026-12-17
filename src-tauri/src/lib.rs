mod commands;
mod generation;
mod state;
mod updates;

use state::AppState;
use std::sync::Arc;
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use yuai_core::credentials::system_store;
use yuai_core::db::Store;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let store = Store::open(data_dir.join("yuai.sqlite3"))?;
            app.manage(Arc::new(AppState::new(
                Store::open_in_memory()?,
                store,
                system_store(),
                data_dir,
            )));
            if app
                .global_shortcut()
                .on_shortcut("Control+Alt+Y", |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                })
                .is_err()
            {
                eprintln!("YuAI: Ctrl+Alt+Y unavailable");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::scratch_chat,
            commands::fork_chat,
            commands::remove_turn,
            commands::create_conversation,
            commands::get_conversation,
            commands::rename_conversation,
            commands::pin_conversation,
            commands::set_system_prompt,
            commands::set_conversation_provider,
            commands::delete_conversation,
            commands::save_draft,
            commands::search_conversations,
            commands::export_conversation,
            commands::upsert_provider,
            commands::delete_provider,
            commands::refresh_models,
            commands::test_connection,
            commands::test_inference,
            commands::send_message,
            commands::stop_generation,
            commands::set_active_version,
            commands::save_settings,
            commands::save_network,
            commands::get_usage,
            commands::known_models,
            commands::set_model_price,
            commands::delete_model_price,
            commands::data_info,
            commands::backup_database,
            commands::restore_database,
            commands::clear_all_data,
            commands::web_search,
            updates::find_release,
        ])
        .run(tauri::generate_context!())
        .expect("YuAI 启动失败");
}
