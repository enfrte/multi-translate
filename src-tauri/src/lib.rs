mod commands;
mod logging;
mod menu;
mod mymemory;
mod settings;
mod state;
mod translations;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let state = state::AppState::new(app.handle()).map_err(|error| {
                Box::<dyn std::error::Error>::from(std::io::Error::other(error))
            })?;
            app.manage(state);
            menu::install(app.handle())?;
            Ok(())
        })
        .on_menu_event(|app, event| {
            menu::handle_event(app, event.id().as_ref());
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::get_app_info,
            commands::link_file,
            commands::relink_file,
            commands::unlink_file,
            commands::reload_file,
            commands::set_source_file,
            commands::save_translation,
            commands::add_translation,
            commands::translate_text,
            commands::update_contact_email,
            commands::update_file_meta,
            commands::get_error_logs,
            commands::open_log,
            commands::open_log_folder,
            commands::open_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Multi Translate");
}
