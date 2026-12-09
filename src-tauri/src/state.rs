use crate::logging::{redact_email, ErrorLogger};
use crate::mymemory::{MyMemoryClient, Translator};
use crate::settings::{self, LinkedFile, Settings};
use crate::translations::{diff_entries, Entry, FileCache, FileStatus, LoadedFile};
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use tauri::Manager;
use tauri_plugin_store::Store;

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub store: Arc<Store<tauri::Wry>>,
    pub logger: ErrorLogger,
    pub translator: Arc<dyn Translator>,
    pub email: Arc<RwLock<Option<String>>>,
    pub write_lock: Arc<tokio::sync::Mutex<()>>,
    pub file_cache: FileCache,
    pub settings_warning: Option<String>,
}

impl AppState {
    pub fn new(app: &tauri::AppHandle) -> Result<Self, String> {
        let handle = settings::load(app)?;
        let logger = ErrorLogger::new(app);
        if let Some(warning) = &handle.load_warning {
            logger.log("settings", warning);
        }

        let email = handle.settings.contact_email.clone();
        let client = MyMemoryClient::new(email.clone())
            .map_err(|e| format!("Could not initialize translation client: {e}"))?;
        let email_handle = client.email_handle();
        let translator: Arc<dyn Translator> = Arc::new(client);

        Ok(Self {
            settings: Mutex::new(handle.settings),
            store: handle.store,
            logger,
            translator,
            email: email_handle,
            write_lock: Arc::new(tokio::sync::Mutex::new(())),
            file_cache: FileCache::new(),
            settings_warning: handle.load_warning,
        })
    }

    pub fn settings_snapshot(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn persist(&self, settings: &Settings) -> Result<(), String> {
        settings::save(&self.store, settings)
    }

    pub fn set_email(&self, email: Option<String>) {
        if let Ok(mut guard) = self.email.write() {
            *guard = email;
        }
    }

    pub fn log_error(&self, context: &str, message: &str) {
        let email = self.email.read().ok().and_then(|guard| guard.clone());
        let message = redact_email(message, email.as_deref());
        self.logger.log(context, &message);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub path: String,
    pub language_code: String,
    pub flag_country_code: String,
    pub status: FileStatus,
    pub error: Option<String>,
    pub error_line: Option<usize>,
    pub error_column: Option<usize>,
    pub entries: Vec<Entry>,
    pub duplicate_keys: Vec<String>,
    pub is_source: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyReportFile {
    pub path: String,
    pub status: FileStatus,
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    pub duplicate_keys: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyReport {
    pub source_path: Option<String>,
    pub source_status: FileStatus,
    pub source_error: Option<String>,
    pub files: Vec<KeyReportFile>,
    pub has_issues: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStateDto {
    pub linked_files: Vec<FileView>,
    pub source_path: Option<String>,
    pub key_report: KeyReport,
    pub contact_email: Option<String>,
    pub page_size: u32,
    pub log_dir: String,
    pub settings_warning: Option<String>,
}

pub fn load_state(app: &tauri::AppHandle, log_file_errors: bool) -> AppStateDto {
    let state = app.state::<AppState>();
    let settings = state.settings_snapshot();
    let source_path = settings.source_path.clone();

    let mut views = Vec::with_capacity(settings.linked_files.len());
    let mut loaded_files = Vec::with_capacity(settings.linked_files.len());

    for linked in &settings.linked_files {
        let loaded = state.file_cache.load(Path::new(&linked.path));
        if log_file_errors {
            if let Some(error) = &loaded.error {
                state
                    .logger
                    .log("load_translation", &format!("{}: {}", linked.path, error));
            }
        }
        let view = view_for(linked, loaded.as_ref(), source_path.as_deref());
        views.push(view);
        loaded_files.push(loaded);
    }

    let source_index = views.iter().position(|view| view.is_source);
    let source_status = source_index
        .map(|index| views[index].status)
        .unwrap_or(FileStatus::Missing);
    let source_error = source_index.and_then(|index| views[index].error.clone());
    let source_entries: Option<&[Entry]> = match source_index {
        Some(index) if views[index].status == FileStatus::Ok => {
            Some(loaded_files[index].entries.as_slice())
        }
        _ => None,
    };

    let mut report_files = Vec::with_capacity(views.len());
    for (index, view) in views.iter().enumerate() {
        let diff = source_entries.and_then(|source| {
            if view.status == FileStatus::Ok {
                Some(diff_entries(source, &loaded_files[index].entries))
            } else {
                None
            }
        });
        report_files.push(KeyReportFile {
            path: view.path.clone(),
            status: view.status,
            missing: diff.as_ref().map(|d| d.missing.clone()).unwrap_or_default(),
            extra: diff.as_ref().map(|d| d.extra.clone()).unwrap_or_default(),
            duplicate_keys: view.duplicate_keys.clone(),
            error: view.error.clone(),
        });
    }

    let has_issues = source_entries.is_none()
        || views.iter().any(|view| view.status != FileStatus::Ok)
        || report_files
            .iter()
            .any(|file| !file.missing.is_empty() || !file.extra.is_empty());

    AppStateDto {
        linked_files: views,
        source_path,
        key_report: KeyReport {
            source_path: settings.source_path.clone(),
            source_status,
            source_error,
            files: report_files,
            has_issues,
        },
        contact_email: settings.contact_email,
        page_size: settings.page_size,
        log_dir: state.logger.dir().to_string_lossy().to_string(),
        settings_warning: state.settings_warning.clone(),
    }
}

fn view_for(linked: &LinkedFile, loaded: &LoadedFile, source_path: Option<&str>) -> FileView {
    FileView {
        path: linked.path.clone(),
        language_code: linked.language_code.clone(),
        flag_country_code: linked.flag_country_code.clone(),
        status: loaded.status,
        error: loaded.error.clone(),
        error_line: loaded.line,
        error_column: loaded.column,
        entries: loaded.entries.clone(),
        duplicate_keys: loaded.duplicate_keys.clone(),
        is_source: source_path == Some(linked.path.as_str()),
    }
}
