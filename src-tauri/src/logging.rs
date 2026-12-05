use chrono::{DateTime, FixedOffset, Local, SecondsFormat};
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogFile {
    pub date: String,
    pub path: String,
    pub size: u64,
}

pub struct ErrorLogger {
    dir: PathBuf,
    write_lock: Mutex<()>,
}

impl ErrorLogger {
    pub fn new(app: &tauri::AppHandle) -> Self {
        let dir = app
            .path()
            .app_log_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("multi-translate-logs"));
        let _ = fs::create_dir_all(&dir);
        Self {
            dir,
            write_lock: Mutex::new(()),
        }
    }

    #[cfg(test)]
    pub fn with_dir(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self {
            dir,
            write_lock: Mutex::new(()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn log(&self, context: &str, message: &str) {
        let now = Local::now().fixed_offset();
        if let Err(err) = self.log_at(now, context, message) {
            eprintln!("[ERROR] could not write error log: {err}");
        }
    }

    pub fn log_at(
        &self,
        now: DateTime<FixedOffset>,
        context: &str,
        message: &str,
    ) -> std::io::Result<()> {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let date = now.format("%Y-%m-%d").to_string();
        let path = self.dir.join(format!("{date}-error-log.txt"));
        let line = format!(
            "{} [ERROR] {}: {}\n",
            now.to_rfc3339_opts(SecondsFormat::Secs, false),
            sanitize(context),
            sanitize(message)
        );

        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(line.as_bytes())?;
        file.flush()
    }

    pub fn today_path(&self) -> PathBuf {
        let date = Local::now().format("%Y-%m-%d").to_string();
        self.dir.join(format!("{date}-error-log.txt"))
    }

    pub fn list_logs(&self) -> Vec<LogFile> {
        let mut logs = Vec::new();
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return logs;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !is_log_filename(name) {
                continue;
            }
            let date = name[..10].to_string();
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            logs.push(LogFile {
                date,
                path: path.to_string_lossy().to_string(),
                size,
            });
        }
        logs.sort_by(|a, b| b.date.cmp(&a.date));
        logs
    }
}

fn sanitize(value: &str) -> String {
    value
        .replace('\r', " ")
        .replace('\n', " ")
        .trim()
        .to_string()
}

fn is_log_filename(name: &str) -> bool {
    if name.len() != 24 || !name.ends_with("-error-log.txt") {
        return false;
    }
    let date = &name[..10];
    let bytes = date.as_bytes();
    bytes[4] == b'-'
        && bytes[7] == b'-'
        && date[..4].parse::<u16>().is_ok()
        && date[5..7].parse::<u8>().is_ok()
        && date[8..10].parse::<u8>().is_ok()
}

pub fn mask_email(email: &str) -> String {
    let Some((local, domain)) = email.split_once('@') else {
        return "***".to_string();
    };
    let local = local
        .chars()
        .next()
        .map(|c| format!("{c}***"))
        .unwrap_or_else(|| "***".to_string());
    let mut parts = domain.split('.');
    let first = parts.next().unwrap_or("");
    let last = parts.last().unwrap_or("");
    let domain = if first.is_empty() || last.is_empty() || first == last {
        "***".to_string()
    } else {
        format!("{}***.{}", first.chars().next().unwrap_or('*'), last)
    };
    format!("{local}@{domain}")
}

pub fn redact_email(message: &str, email: Option<&str>) -> String {
    match email {
        Some(email) if !email.is_empty() => message.replace(email, &mask_email(email)),
        _ => message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn fixed_now() -> DateTime<FixedOffset> {
        FixedOffset::east_opt(2 * 3600)
            .unwrap()
            .with_ymd_and_hms(2026, 12, 4, 14, 3, 22)
            .unwrap()
    }

    #[test]
    fn writes_dated_line_with_local_offset() {
        let dir = tempfile::tempdir().unwrap();
        let logger = ErrorLogger::with_dir(dir.path().to_path_buf());
        logger
            .log_at(fixed_now(), "save_translation", "disk full\nsecond line")
            .unwrap();

        let path = dir.path().join("2026-12-04-error-log.txt");
        let content = fs::read_to_string(path).unwrap();
        assert_eq!(
            content,
            "2026-12-04T14:03:22+02:00 [ERROR] save_translation: disk full second line\n"
        );
    }

    #[test]
    fn appends_only() {
        let dir = tempfile::tempdir().unwrap();
        let logger = ErrorLogger::with_dir(dir.path().to_path_buf());
        logger.log_at(fixed_now(), "one", "first").unwrap();
        logger.log_at(fixed_now(), "two", "second").unwrap();
        let content = fs::read_to_string(dir.path().join("2026-12-04-error-log.txt")).unwrap();
        assert_eq!(content.lines().count(), 2);
        assert!(content.contains("first"));
        assert!(content.contains("second"));
    }

    #[test]
    fn lists_logs_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("2026-12-03-error-log.txt"), "a").unwrap();
        fs::write(dir.path().join("2026-12-04-error-log.txt"), "bb").unwrap();
        fs::write(dir.path().join("not-a-log.txt"), "cc").unwrap();
        let logger = ErrorLogger::with_dir(dir.path().to_path_buf());
        let logs = logger.list_logs();
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].date, "2026-12-04");
        assert_eq!(logs[0].size, 2);
        assert_eq!(logs[1].date, "2026-12-03");
    }

    #[test]
    fn masks_emails() {
        assert_eq!(mask_email("leon@example.com"), "l***@e***.com");
        assert_eq!(mask_email("a@b.co.uk"), "a***@b***.uk");
        assert_eq!(mask_email("not-an-email"), "***");
        assert_eq!(
            redact_email(
                "request failed for leon@example.com",
                Some("leon@example.com")
            ),
            "request failed for l***@e***.com"
        );
    }
}
