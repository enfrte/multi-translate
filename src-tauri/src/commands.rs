use crate::logging::LogFile;
use crate::mymemory::Translation;
use crate::settings::{self, LinkedFile};
use crate::state::{load_state, AppState, AppStateDto};
use crate::translations::{self, FileStatus, LoadedFile};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
}

impl CommandError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            path: None,
            key: None,
            line: None,
            column: None,
        }
    }

    fn path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    fn position(mut self, line: Option<usize>, column: Option<usize>) -> Self {
        self.line = line;
        self.column = column;
        self
    }
}

type CmdResult<T> = Result<T, CommandError>;

fn log_err(state: &AppState, context: &str, error: CommandError) -> CommandError {
    let mut detail = error.message.clone();
    if let Some(path) = &error.path {
        detail.push_str(&format!(" (file: {path})"));
    }
    if let Some(key) = &error.key {
        detail.push_str(&format!(" (key: {key})"));
    }
    state.log_error(context, &format!("[{}] {}", error.code, detail));
    error
}

#[tauri::command]
pub fn get_app_state(app: tauri::AppHandle) -> CmdResult<AppStateDto> {
    Ok(load_state(&app, true))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub log_dir: String,
    pub config_dir: String,
}

#[tauri::command]
pub fn get_app_info(app: tauri::AppHandle) -> CmdResult<AppInfo> {
    let state = app.state::<AppState>();
    let info = app.package_info();
    let config_dir = app
        .path()
        .app_config_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(AppInfo {
        name: info.name.clone(),
        version: info.version.to_string(),
        log_dir: state.logger.dir().to_string_lossy().to_string(),
        config_dir,
    })
}

#[tauri::command]
pub async fn link_file(
    app: tauri::AppHandle,
    path: String,
    language_code: String,
    flag_country_code: String,
) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let path = path.trim().to_string();
    let language = language_code.trim().to_lowercase();
    let flag = flag_country_code.trim().to_lowercase();

    if path.is_empty() {
        return Err(log_err(
            &state,
            "link_file",
            CommandError::new("invalid_path", "Choose a translation file"),
        ));
    }
    if language.is_empty() {
        return Err(log_err(
            &state,
            "link_file",
            CommandError::new("invalid_language", "Choose a language"),
        ));
    }
    let flag = if flag.is_empty() {
        settings::default_flag(&language).to_string()
    } else {
        flag
    };

    let mut current = state.settings_snapshot();
    if current
        .linked_files
        .iter()
        .any(|file| file.language_code.eq_ignore_ascii_case(&language))
    {
        return Err(log_err(
            &state,
            "link_file",
            CommandError::new(
                "duplicate_language",
                format!("The language \"{language}\" is already linked"),
            ),
        ));
    }
    if current
        .linked_files
        .iter()
        .any(|file| same_path(&file.path, &path))
    {
        return Err(log_err(
            &state,
            "link_file",
            CommandError::new("duplicate_file", "That file is already linked").path(path.clone()),
        ));
    }

    let loaded = state.file_cache.load(Path::new(&path));
    match loaded.status {
        FileStatus::Missing => {
            return Err(log_err(
                &state,
                "link_file",
                CommandError::new("file_not_found", "File not found").path(path),
            ))
        }
        FileStatus::Invalid => {
            return Err(log_err(
                &state,
                "link_file",
                CommandError::new(
                    "invalid_json",
                    loaded
                        .error
                        .clone()
                        .unwrap_or_else(|| "Invalid translation file".to_string()),
                )
                .path(path)
                .position(loaded.line, loaded.column),
            ))
        }
        FileStatus::Ok => {}
    }

    current.linked_files.push(LinkedFile {
        path: path.clone(),
        language_code: language,
        flag_country_code: flag,
    });
    if current.source_path.is_none() {
        current.source_path = Some(path);
    }

    if let Err(err) = state.persist(&current) {
        return Err(log_err(
            &state,
            "link_file",
            CommandError::new("settings_write_failed", err),
        ));
    }
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = current;

    Ok(load_state(&app, true))
}

#[tauri::command]
pub async fn relink_file(
    app: tauri::AppHandle,
    old_path: String,
    new_path: String,
) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let new_path = new_path.trim().to_string();
    let mut current = state.settings_snapshot();

    let Some(index) = current
        .linked_files
        .iter()
        .position(|file| same_path(&file.path, &old_path))
    else {
        return Err(log_err(
            &state,
            "relink_file",
            CommandError::new("not_linked", "That file is not linked").path(old_path),
        ));
    };

    if current
        .linked_files
        .iter()
        .enumerate()
        .any(|(i, file)| i != index && same_path(&file.path, &new_path))
    {
        return Err(log_err(
            &state,
            "relink_file",
            CommandError::new("duplicate_file", "That file is already linked")
                .path(new_path.clone()),
        ));
    }

    let loaded = state.file_cache.load(Path::new(&new_path));
    match loaded.status {
        FileStatus::Missing => {
            return Err(log_err(
                &state,
                "relink_file",
                CommandError::new("file_not_found", "File not found").path(new_path),
            ))
        }
        FileStatus::Invalid => {
            return Err(log_err(
                &state,
                "relink_file",
                CommandError::new(
                    "invalid_json",
                    loaded
                        .error
                        .clone()
                        .unwrap_or_else(|| "Invalid translation file".to_string()),
                )
                .path(new_path)
                .position(loaded.line, loaded.column),
            ))
        }
        FileStatus::Ok => {}
    }

    let old = current.linked_files[index].path.clone();
    current.linked_files[index].path = new_path.clone();
    if current
        .source_path
        .as_ref()
        .is_some_and(|source| same_path(source, &old))
    {
        current.source_path = Some(new_path);
    }

    if let Err(err) = state.persist(&current) {
        return Err(log_err(
            &state,
            "relink_file",
            CommandError::new("settings_write_failed", err),
        ));
    }
    state.file_cache.invalidate(Path::new(&old));
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = current;

    Ok(load_state(&app, true))
}

#[tauri::command]
pub async fn unlink_file(app: tauri::AppHandle, path: String) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let mut current = state.settings_snapshot();

    let Some(index) = current
        .linked_files
        .iter()
        .position(|file| same_path(&file.path, &path))
    else {
        return Err(log_err(
            &state,
            "unlink_file",
            CommandError::new("not_linked", "That file is not linked").path(path),
        ));
    };

    let removed = current.linked_files.remove(index);
    if current
        .source_path
        .as_ref()
        .is_some_and(|source| same_path(source, &removed.path))
    {
        current.source_path = current.linked_files.first().map(|file| file.path.clone());
    }

    if let Err(err) = state.persist(&current) {
        return Err(log_err(
            &state,
            "unlink_file",
            CommandError::new("settings_write_failed", err),
        ));
    }
    state.file_cache.invalidate(Path::new(&removed.path));
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = current;

    Ok(load_state(&app, true))
}

#[tauri::command]
pub async fn reload_file(app: tauri::AppHandle, path: String) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let current = state.settings_snapshot();
    if !current
        .linked_files
        .iter()
        .any(|file| same_path(&file.path, &path))
    {
        return Err(log_err(
            &state,
            "reload_file",
            CommandError::new("not_linked", "That file is not linked").path(path),
        ));
    }
    state.file_cache.invalidate(Path::new(&path));
    Ok(load_state(&app, true))
}

#[tauri::command]
pub async fn set_source_file(app: tauri::AppHandle, path: String) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let mut current = state.settings_snapshot();
    let Some(file) = current
        .linked_files
        .iter()
        .find(|file| same_path(&file.path, &path))
    else {
        return Err(log_err(
            &state,
            "set_source_file",
            CommandError::new("not_linked", "That file is not linked").path(path),
        ));
    };
    current.source_path = Some(file.path.clone());

    if let Err(err) = state.persist(&current) {
        return Err(log_err(
            &state,
            "set_source_file",
            CommandError::new("settings_write_failed", err),
        ));
    }
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = current;

    Ok(load_state(&app, true))
}

#[tauri::command]
pub async fn save_translation(
    app: tauri::AppHandle,
    path: String,
    key: String,
    value: String,
) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let current = state.settings_snapshot();
    if !current
        .linked_files
        .iter()
        .any(|file| same_path(&file.path, &path))
    {
        return Err(log_err(
            &state,
            "save_translation",
            CommandError::new("not_linked", "That file is not linked").path(path),
        ));
    }
    if key.is_empty() {
        return Err(log_err(
            &state,
            "save_translation",
            CommandError::new("invalid_key", "Key must not be empty").key(key),
        ));
    }

    let write_lock = Arc::clone(&state.write_lock);
    let _guard = write_lock.lock().await;

    match translations::save_translation_file(Path::new(&path), &key, &value) {
        Ok(result) => {
            state.file_cache.store(Path::new(&path), result.file);
        }
        Err(err) => {
            state.file_cache.invalidate(Path::new(&path));
            let error = save_command_error(&path, &key, err);
            return Err(log_err(&state, "save_translation", error));
        }
    }
    drop(_guard);

    Ok(load_state(&app, false))
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddValue {
    pub path: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileWriteResult {
    pub path: String,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOutcome {
    pub state: AppStateDto,
    pub results: Vec<FileWriteResult>,
}

#[tauri::command]
pub async fn add_translation(
    app: tauri::AppHandle,
    key: String,
    values: Vec<AddValue>,
) -> CmdResult<AddOutcome> {
    let state = app.state::<AppState>();
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err(log_err(
            &state,
            "add_translation",
            CommandError::new("invalid_key", "Key must not be empty"),
        ));
    }

    let current = state.settings_snapshot();
    if current.linked_files.is_empty() {
        return Err(log_err(
            &state,
            "add_translation",
            CommandError::new("no_files", "No translation files are linked"),
        ));
    }

    let values_by_path: std::collections::HashMap<String, String> = values
        .into_iter()
        .map(|value| (value.path, value.value))
        .collect();

    // Refuse the whole operation if the key already exists in any readable file.
    // Reuse these cached copies while adding so each file is validated once.
    let mut loaded_files: std::collections::HashMap<String, Arc<LoadedFile>> =
        std::collections::HashMap::with_capacity(current.linked_files.len());
    for linked in &current.linked_files {
        let loaded = state.file_cache.load(Path::new(&linked.path));
        if loaded.status == FileStatus::Ok && loaded.entries.iter().any(|entry| entry.key == key) {
            return Err(log_err(
                &state,
                "add_translation",
                CommandError::new(
                    "duplicate_key",
                    format!("The key \"{key}\" already exists in {}", linked.path),
                )
                .path(linked.path.clone())
                .key(key),
            ));
        }
        loaded_files.insert(linked.path.clone(), loaded);
    }

    let write_lock = Arc::clone(&state.write_lock);
    let _guard = write_lock.lock().await;

    let mut results = Vec::with_capacity(current.linked_files.len());
    for linked in &current.linked_files {
        let loaded = loaded_files
            .get(&linked.path)
            .expect("loaded file missing from cache");
        if loaded.status != FileStatus::Ok {
            let message = if loaded.status == FileStatus::Missing {
                "File is missing; skipped".to_string()
            } else {
                format!(
                    "File is invalid; skipped: {}",
                    loaded
                        .error
                        .clone()
                        .unwrap_or_else(|| "unknown error".to_string())
                )
            };
            state.log_error(
                "add_translation",
                &format!("{} (key: {key}): {message}", linked.path),
            );
            results.push(FileWriteResult {
                path: linked.path.clone(),
                ok: false,
                error: Some(message),
            });
            continue;
        }

        let value = values_by_path
            .get(&linked.path)
            .cloned()
            .unwrap_or_default();
        match translations::append_key_file(Path::new(&linked.path), &key, &value) {
            Ok(file) => {
                state.file_cache.store(Path::new(&linked.path), file);
                results.push(FileWriteResult {
                    path: linked.path.clone(),
                    ok: true,
                    error: None,
                });
            }
            Err(err) => {
                state.file_cache.invalidate(Path::new(&linked.path));
                let error = save_command_error(&linked.path, &key, err);
                state.log_error(
                    "add_translation",
                    &format!(
                        "[{}] {} (file: {}, key: {key})",
                        error.code, error.message, linked.path
                    ),
                );
                results.push(FileWriteResult {
                    path: linked.path.clone(),
                    ok: false,
                    error: Some(error.message),
                });
            }
        }
    }
    drop(_guard);

    Ok(AddOutcome {
        state: load_state(&app, false),
        results,
    })
}

#[tauri::command]
pub async fn translate_text(
    app: tauri::AppHandle,
    text: String,
    from: String,
    to: String,
) -> CmdResult<Translation> {
    if text.trim().is_empty() {
        return Err(CommandError::new(
            "empty_text",
            "There is no text to translate",
        ));
    }
    let translator = {
        let state = app.state::<AppState>();
        Arc::clone(&state.translator)
    };

    match translator.translate(&text, &from, &to).await {
        Ok(translation) => Ok(translation),
        Err(err) => {
            let state = app.state::<AppState>();
            state.log_error(
                "translate_text",
                &format!("{from}->{to}: [{}] {err}", err.code()),
            );
            Err(CommandError::new(err.code(), err.to_string()))
        }
    }
}

#[tauri::command]
pub async fn update_settings(
    app: tauri::AppHandle,
    contact_email: Option<String>,
    page_size: u32,
) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let email = match settings::normalize_email(contact_email) {
        Ok(email) => email,
        Err(message) => {
            return Err(log_err(
                &state,
                "update_settings",
                CommandError::new("invalid_email", message),
            ))
        }
    };

    if page_size > settings::MAX_PAGE_SIZE {
        return Err(log_err(
            &state,
            "update_settings",
            CommandError::new(
                "invalid_page_size",
                format!(
                    "Results per page must be between 1 and {}, or 0 to disable pagination",
                    settings::MAX_PAGE_SIZE
                ),
            ),
        ));
    }

    let mut current = state.settings_snapshot();
    current.contact_email = email.clone();
    current.page_size = page_size;
    if let Err(err) = state.persist(&current) {
        return Err(log_err(
            &state,
            "update_settings",
            CommandError::new("settings_write_failed", err),
        ));
    }
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = current;
    state.set_email(email);

    Ok(load_state(&app, false))
}

#[tauri::command]
pub async fn update_file_meta(
    app: tauri::AppHandle,
    path: String,
    language_code: String,
    flag_country_code: String,
) -> CmdResult<AppStateDto> {
    let state = app.state::<AppState>();
    let mut current = state.settings_snapshot();
    let Some(index) = current
        .linked_files
        .iter()
        .position(|file| same_path(&file.path, &path))
    else {
        return Err(log_err(
            &state,
            "update_file_meta",
            CommandError::new("not_linked", "That file is not linked").path(path),
        ));
    };

    let language = language_code.trim().to_lowercase();
    if language.is_empty() {
        return Err(log_err(
            &state,
            "update_file_meta",
            CommandError::new("invalid_language", "Language must not be empty"),
        ));
    }
    if current
        .linked_files
        .iter()
        .enumerate()
        .any(|(i, file)| i != index && file.language_code.eq_ignore_ascii_case(&language))
    {
        return Err(log_err(
            &state,
            "update_file_meta",
            CommandError::new(
                "duplicate_language",
                format!("The language \"{language}\" is already linked"),
            ),
        ));
    }

    let flag = flag_country_code.trim().to_lowercase();
    current.linked_files[index].language_code = language.clone();
    current.linked_files[index].flag_country_code = if flag.is_empty() {
        settings::default_flag(&language).to_string()
    } else {
        flag
    };

    if let Err(err) = state.persist(&current) {
        return Err(log_err(
            &state,
            "update_file_meta",
            CommandError::new("settings_write_failed", err),
        ));
    }
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = current;

    Ok(load_state(&app, true))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorLogs {
    pub today: Option<String>,
    pub logs: Vec<LogFile>,
}

#[tauri::command]
pub fn get_error_logs(app: tauri::AppHandle) -> CmdResult<ErrorLogs> {
    let state = app.state::<AppState>();
    let today_path = state.logger.today_path();
    let today = today_path
        .is_file()
        .then(|| today_path.to_string_lossy().to_string());
    Ok(ErrorLogs {
        today,
        logs: state.logger.list_logs(),
    })
}

#[tauri::command]
pub async fn open_log(app: tauri::AppHandle, path: String) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let logs = state.logger.list_logs();
    if !logs.iter().any(|log| log.path == path) {
        return Err(log_err(
            &state,
            "open_log",
            CommandError::new("unknown_log", "That error log does not exist").path(path),
        ));
    }
    if let Err(err) = app.opener().open_path(&path, None::<&str>) {
        return Err(log_err(
            &state,
            "open_log",
            CommandError::new("open_failed", format!("Could not open error log: {err}")).path(path),
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn open_log_folder(app: tauri::AppHandle) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let dir = state.logger.dir().to_path_buf();
    if let Err(err) = std::fs::create_dir_all(&dir) {
        return Err(log_err(
            &state,
            "open_log_folder",
            CommandError::new("io_error", format!("Could not create log folder: {err}")),
        ));
    }
    if let Err(err) = app
        .opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
    {
        return Err(log_err(
            &state,
            "open_log_folder",
            CommandError::new("open_failed", format!("Could not open log folder: {err}")),
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn open_url(app: tauri::AppHandle, url: String) -> CmdResult<()> {
    let state = app.state::<AppState>();
    if !url.starts_with("https://") {
        return Err(log_err(
            &state,
            "open_url",
            CommandError::new("invalid_url", "Only HTTPS links can be opened").path(url),
        ));
    }
    if let Err(err) = app.opener().open_url(&url, None::<&str>) {
        return Err(log_err(
            &state,
            "open_url",
            CommandError::new("open_failed", format!("Could not open link: {err}")).path(url),
        ));
    }
    Ok(())
}

fn save_command_error(path: &str, key: &str, err: translations::SaveError) -> CommandError {
    CommandError::new(err.code(), err.to_string())
        .path(path)
        .key(key)
}

fn same_path(a: &str, b: &str) -> bool {
    let a = PathBuf::from(a);
    let b = PathBuf::from(b);
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(&a), std::fs::canonicalize(&b)) {
        return a == b;
    }
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_compare_after_canonicalization() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("en.json");
        std::fs::write(&file, "{}").unwrap();
        let with_dot = dir.path().join(".").join("en.json");
        assert!(same_path(
            file.to_string_lossy().as_ref(),
            with_dot.to_string_lossy().as_ref()
        ));
    }
}
