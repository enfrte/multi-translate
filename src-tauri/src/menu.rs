use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter};

pub const MENU_EVENT: &str = "menu-action";

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let link = MenuItem::with_id(
        app,
        "link-file",
        "Link translation file…",
        true,
        None::<&str>,
    )?;
    let change_source = MenuItem::with_id(
        app,
        "change-source",
        "Change source file…",
        true,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, Some("CmdOrCtrl+Q"))?;
    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &link,
            &change_source,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let error_log = MenuItem::with_id(app, "error-log", "Error log…", true, None::<&str>)?;
    let open_log_folder = MenuItem::with_id(
        app,
        "open-log-folder",
        "Open log folder",
        true,
        None::<&str>,
    )?;
    let about = MenuItem::with_id(app, "about", "About Multi Translate", true, None::<&str>)?;
    let help_menu = Submenu::with_items(
        app,
        "Help",
        true,
        &[
            &error_log,
            &open_log_folder,
            &PredefinedMenuItem::separator(app)?,
            &about,
        ],
    )?;

    #[cfg(target_os = "macos")]
    let app_menu = Submenu::with_items(
        app,
        "Multi Translate",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;

    #[cfg(target_os = "macos")]
    let menu = Menu::with_items(app, &[&app_menu, &file_menu, &help_menu])?;
    #[cfg(not(target_os = "macos"))]
    let menu = Menu::with_items(app, &[&file_menu, &help_menu])?;

    app.set_menu(menu)?;
    Ok(())
}

pub fn handle_event(app: &AppHandle, id: &str) {
    if id == "quit" {
        app.exit(0);
        return;
    }
    let _ = app.emit(MENU_EVENT, id);
}
