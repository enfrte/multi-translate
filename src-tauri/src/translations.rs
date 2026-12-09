use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub key: String,
    pub value: String,
    /// Comment keys that group this entry, outermost first.
    pub group: Vec<String>,
}

/// The JSON document layout. Translation values are referenced by their index in
/// `TranslationFile::entries`; object values are kept as comment groups so the
/// file can be written back with its original structure.
#[derive(Debug, Clone)]
enum Node {
    Entry(usize),
    Group { key: String, children: Vec<Node> },
}

#[derive(Debug, Clone, Default)]
pub struct TranslationFile {
    pub entries: Vec<Entry>,
    nodes: Vec<Node>,
    index: HashMap<String, usize>,
}

impl TranslationFile {
    #[cfg(test)]
    pub fn from_entries(entries: Vec<Entry>) -> Self {
        let mut index = HashMap::new();
        let mut nodes = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            index.insert(entry.key.clone(), i);
            insert_node(&mut nodes, &entry.group, i);
        }
        Self {
            entries,
            nodes,
            index,
        }
    }

    #[cfg(test)]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.index
            .get(key)
            .and_then(|i| self.entries.get(*i))
            .map(|e| e.value.as_str())
    }

    pub fn contains(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn set(&mut self, key: &str, value: &str) -> bool {
        if let Some(i) = self.index.get(key).copied() {
            self.entries[i].value = value.to_string();
            false
        } else {
            let i = self.entries.len();
            self.index.insert(key.to_string(), i);
            self.entries.push(Entry {
                key: key.to_string(),
                value: value.to_string(),
                group: Vec::new(),
            });
            self.nodes.push(Node::Entry(i));
            true
        }
    }

    pub fn to_json_string(&self) -> Result<String, SaveError> {
        let value = nodes_to_value(&self.nodes, &self.entries);
        let mut out = serde_json::to_string_pretty(&value)
            .map_err(|e| SaveError::Serialize(e.to_string()))?;
        out.push('\n');
        Ok(out)
    }
}

#[cfg(test)]
fn insert_node(nodes: &mut Vec<Node>, group: &[String], entry_index: usize) {
    let Some((name, rest)) = group.split_first() else {
        nodes.push(Node::Entry(entry_index));
        return;
    };

    let position = nodes
        .iter()
        .position(|node| matches!(node, Node::Group { key, .. } if key == name));
    let position = match position {
        Some(position) => position,
        None => {
            nodes.push(Node::Group {
                key: name.clone(),
                children: Vec::new(),
            });
            nodes.len() - 1
        }
    };

    if let Node::Group { children, .. } = &mut nodes[position] {
        insert_node(children, rest, entry_index);
    }
}

fn nodes_to_value(nodes: &[Node], entries: &[Entry]) -> Value {
    let mut map = serde_json::Map::new();
    for node in nodes {
        match node {
            Node::Entry(i) => {
                let entry = &entries[*i];
                map.insert(entry.key.clone(), Value::String(entry.value.clone()));
            }
            Node::Group { key, children } => {
                map.insert(key.clone(), nodes_to_value(children, entries));
            }
        }
    }
    Value::Object(map)
}

/// Deserialization helper that keeps object order and catches duplicate keys at
/// every comment-group level. Only strings and objects are accepted as values.
enum RawValue {
    Text(String),
    Object(Vec<(String, RawValue)>),
}

impl<'de> Deserialize<'de> for RawValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RawValueVisitor;

        impl<'de> Visitor<'de> for RawValueVisitor {
            type Value = RawValue;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str(
                    "a JSON object with string translation values and object comment groups",
                )
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RawValue::Text(value.to_string()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(RawValue::Text(value))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut items = Vec::new();
                let mut seen = std::collections::HashSet::new();

                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(de::Error::custom(format!("duplicate key \"{key}\"")));
                    }
                    let value = map.next_value::<RawValue>()?;
                    items.push((key, value));
                }

                Ok(RawValue::Object(items))
            }
        }

        deserializer.deserialize_any(RawValueVisitor)
    }
}

fn build_nodes(
    items: Vec<(String, RawValue)>,
    group: &mut Vec<String>,
    entries: &mut Vec<Entry>,
    index: &mut HashMap<String, usize>,
) -> Result<Vec<Node>, String> {
    let mut nodes = Vec::new();

    for (key, value) in items {
        match value {
            RawValue::Text(value) => {
                if index.contains_key(&key) {
                    return Err(format!("duplicate key \"{key}\""));
                }
                let i = entries.len();
                index.insert(key.clone(), i);
                entries.push(Entry {
                    key,
                    value,
                    group: group.clone(),
                });
                nodes.push(Node::Entry(i));
            }
            RawValue::Object(children) => {
                group.push(key.clone());
                let result = build_nodes(children, group, entries, index);
                group.pop();
                nodes.push(Node::Group {
                    key,
                    children: result?,
                });
            }
        }
    }

    Ok(nodes)
}

impl<'de> Deserialize<'de> for TranslationFile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawValue::deserialize(deserializer)?;
        let RawValue::Object(items) = raw else {
            return Err(de::Error::custom(
                "the top-level JSON value must be an object",
            ));
        };

        let mut file = TranslationFile::default();
        file.nodes = build_nodes(items, &mut Vec::new(), &mut file.entries, &mut file.index)
            .map_err(de::Error::custom)?;
        Ok(file)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParseError {
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

impl ParseError {
    fn from_serde(err: serde_json::Error) -> Self {
        let line = err.line();
        let column = err.column();
        Self {
            message: err.to_string(),
            line: if line > 0 { Some(line) } else { None },
            column: if column > 0 { Some(column) } else { None },
        }
    }

    #[cfg(test)]
    pub fn duplicate_keys(&self) -> Vec<String> {
        duplicate_keys_from_message(&self.message)
    }
}

fn duplicate_keys_from_message(message: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = message;
    while let Some(start) = rest.find("duplicate key \"") {
        let after = &rest[start + "duplicate key \"".len()..];
        if let Some(end) = after.find('"') {
            keys.push(after[..end].to_string());
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    keys
}

pub fn parse_translation_json(text: &str) -> Result<TranslationFile, ParseError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Ok(TranslationFile::default());
    }
    serde_json::from_str(text).map_err(ParseError::from_serde)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileStatus {
    Ok,
    Missing,
    Invalid,
}

#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub status: FileStatus,
    pub entries: Vec<Entry>,
    pub error: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub duplicate_keys: Vec<String>,
}

impl LoadedFile {
    pub fn ok(file: TranslationFile) -> Self {
        Self {
            status: FileStatus::Ok,
            entries: file.entries,
            error: None,
            line: None,
            column: None,
            duplicate_keys: Vec::new(),
        }
    }

    pub fn missing() -> Self {
        Self {
            status: FileStatus::Missing,
            entries: Vec::new(),
            error: Some("File not found".to_string()),
            line: None,
            column: None,
            duplicate_keys: Vec::new(),
        }
    }

    pub fn invalid(message: impl Into<String>, line: Option<usize>, column: Option<usize>) -> Self {
        let message = message.into();
        let duplicate_keys = duplicate_keys_from_message(&message);
        Self {
            status: FileStatus::Invalid,
            entries: Vec::new(),
            error: Some(message),
            line,
            column,
            duplicate_keys,
        }
    }
}

pub fn load_file(path: &Path) -> LoadedFile {
    match fs::metadata(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return LoadedFile::missing(),
        Err(err) => {
            return LoadedFile::invalid(format!("Could not read file metadata: {err}"), None, None)
        }
        Ok(meta) if !meta.is_file() => {
            return LoadedFile::invalid("Path is not a regular file", None, None)
        }
        Ok(_) => {}
    }

    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return LoadedFile::missing(),
        Err(err) => return LoadedFile::invalid(format!("Could not read file: {err}"), None, None),
    };

    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => {
            return LoadedFile::invalid(
                format!(
                    "File is not valid UTF-8 (byte offset {})",
                    err.utf8_error().valid_up_to()
                ),
                None,
                None,
            )
        }
    };

    match parse_translation_json(&text) {
        Ok(file) => LoadedFile::ok(file),
        Err(err) => LoadedFile::invalid(err.message, err.line, err.column),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

#[derive(Debug)]
struct CachedFile {
    stamp: FileStamp,
    loaded: Arc<LoadedFile>,
}

/// Caches parsed translation files and invalidates entries when the file's
/// modification time or size changes. External edits are picked up on the next
/// load while unchanged files are not read and parsed again.
#[derive(Debug, Default)]
pub struct FileCache {
    files: Mutex<HashMap<PathBuf, CachedFile>>,
}

impl FileCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(&self, path: &Path) -> Arc<LoadedFile> {
        let metadata = match fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.remove(path);
                return Arc::new(LoadedFile::missing());
            }
            Err(err) => {
                self.remove(path);
                return Arc::new(LoadedFile::invalid(
                    format!("Could not read file metadata: {err}"),
                    None,
                    None,
                ));
            }
        };

        if !metadata.is_file() {
            self.remove(path);
            return Arc::new(LoadedFile::invalid("Path is not a regular file", None, None));
        }

        let stamp = FileStamp {
            modified: metadata.modified().ok(),
            len: metadata.len(),
        };

        if let Some(cached) = self.files.lock().unwrap_or_else(|e| e.into_inner()).get(path) {
            if cached.stamp == stamp {
                return Arc::clone(&cached.loaded);
            }
        }

        let loaded = Arc::new(load_file(path));
        if loaded.status != FileStatus::Missing {
            self.files
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    path.to_path_buf(),
                    CachedFile {
                        stamp,
                        loaded: Arc::clone(&loaded),
                    },
                );
        }
        loaded
    }

    /// Stores a file that was just written, using its current metadata stamp.
    pub fn store(&self, path: &Path, file: TranslationFile) {
        let stamp = match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => FileStamp {
                modified: metadata.modified().ok(),
                len: metadata.len(),
            },
            _ => {
                self.remove(path);
                return;
            }
        };

        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                path.to_path_buf(),
                CachedFile {
                    stamp,
                    loaded: Arc::new(LoadedFile::ok(file)),
                },
            );
    }

    pub fn invalidate(&self, path: &Path) {
        self.remove(path);
    }

    fn remove(&self, path: &Path) {
        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(path);
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("File not found")]
    Missing,
    #[error("Could not read file: {0}")]
    Read(String),
    #[error("{0}")]
    InvalidJson(String),
    #[error("File is not valid UTF-8")]
    InvalidUtf8,
    #[error("Key \"{0}\" already exists")]
    DuplicateKey(String),
    #[error("Could not serialize translation file: {0}")]
    Serialize(String),
    #[error("Could not write file: {0}")]
    Write(String),
}

impl SaveError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Missing => "file_not_found",
            Self::Read(_) | Self::Write(_) => "io_error",
            Self::InvalidJson(_) => "invalid_json",
            Self::InvalidUtf8 => "invalid_utf8",
            Self::DuplicateKey(_) => "duplicate_key",
            Self::Serialize(_) => "serialize_error",
        }
    }
}

fn read_text(path: &Path) -> Result<String, SaveError> {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| SaveError::InvalidUtf8),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(SaveError::Missing),
        Err(err) => Err(SaveError::Read(err.to_string())),
    }
}

fn parse_for_save(path: &Path, text: &str) -> Result<TranslationFile, SaveError> {
    parse_translation_json(text).map_err(|err| {
        let mut message = format!("Invalid JSON in {}: {}", path.display(), err.message);
        if let (Some(line), Some(column)) = (err.line, err.column) {
            message.push_str(&format!(" (line {line}, column {column})"));
        }
        SaveError::InvalidJson(message)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveOutcome {
    pub appended: bool,
}

#[derive(Debug)]
pub struct SaveResult {
    /// Kept for callers that care whether a key was appended. The Tauri
    /// command only needs `file` to refresh the parse cache.
    #[allow(dead_code)]
    pub outcome: SaveOutcome,
    pub file: TranslationFile,
}

/// Saves a key and returns the file that was written so callers can refresh
/// their caches without re-reading and re-parsing it.
pub fn save_translation_file(
    path: &Path,
    key: &str,
    value: &str,
) -> Result<SaveResult, SaveError> {
    let text = read_text(path)?;
    let mut file = parse_for_save(path, &text)?;
    let appended = file.set(key, value);
    let serialized = file.to_json_string()?;
    atomic_write(path, &serialized)?;
    Ok(SaveResult {
        outcome: SaveOutcome { appended },
        file,
    })
}

#[cfg(test)]
pub fn save_translation(path: &Path, key: &str, value: &str) -> Result<SaveOutcome, SaveError> {
    save_translation_file(path, key, value).map(|result| result.outcome)
}

/// Appends a key and returns the file that was written so callers can refresh
/// their caches without re-reading and re-parsing it.
pub fn append_key_file(
    path: &Path,
    key: &str,
    value: &str,
) -> Result<TranslationFile, SaveError> {
    let text = read_text(path)?;
    let mut file = parse_for_save(path, &text)?;
    if file.contains(key) {
        return Err(SaveError::DuplicateKey(key.to_string()));
    }
    file.set(key, value);
    let serialized = file.to_json_string()?;
    atomic_write(path, &serialized)?;
    Ok(file)
}

#[cfg(test)]
pub fn append_key(path: &Path, key: &str, value: &str) -> Result<(), SaveError> {
    append_key_file(path, key, value).map(|_| ())
}

fn temp_path_for(path: &Path) -> Result<PathBuf, SaveError> {
    let parent = path
        .parent()
        .ok_or_else(|| SaveError::Write("File has no parent directory".to_string()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| SaveError::Write("File has no name".to_string()))?
        .to_string_lossy();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(parent.join(format!(".{file_name}.tmp-{}-{nanos}", std::process::id())))
}

pub fn atomic_write(path: &Path, contents: &str) -> Result<(), SaveError> {
    let tmp = temp_path_for(path)?;

    let result = (|| -> Result<(), SaveError> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| SaveError::Write(e.to_string()))?;
        file.write_all(contents.as_bytes())
            .map_err(|e| SaveError::Write(e.to_string()))?;
        file.sync_all()
            .map_err(|e| SaveError::Write(e.to_string()))?;
        drop(file);

        if let Ok(metadata) = fs::metadata(path) {
            let _ = fs::set_permissions(&tmp, metadata.permissions());
        }

        fs::rename(&tmp, path).map_err(|e| SaveError::Write(e.to_string()))?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct KeyDiff {
    pub missing: Vec<String>,
    pub extra: Vec<String>,
}

pub fn diff_entries(source: &[Entry], target: &[Entry]) -> KeyDiff {
    let target_keys: std::collections::HashSet<&str> =
        target.iter().map(|entry| entry.key.as_str()).collect();
    let source_keys: std::collections::HashSet<&str> =
        source.iter().map(|entry| entry.key.as_str()).collect();

    let missing = source
        .iter()
        .filter(|entry| !target_keys.contains(entry.key.as_str()))
        .map(|entry| entry.key.clone())
        .collect();
    let extra = target
        .iter()
        .filter(|entry| !source_keys.contains(entry.key.as_str()))
        .map(|entry| entry.key.clone())
        .collect();

    KeyDiff { missing, extra }
}



#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn parse(text: &str) -> TranslationFile {
        parse_translation_json(text).expect("valid JSON")
    }

    #[test]
    fn parses_flat_file_in_order() {
        let file = parse(r#"{"Z_KEY":"z","A_KEY":"a"}"#);
        assert_eq!(
            file.entries,
            vec![
                Entry {
                    key: "Z_KEY".into(),
                    value: "z".into(),
                    group: Vec::new()
                },
                Entry {
                    key: "A_KEY".into(),
                    value: "a".into(),
                    group: Vec::new()
                }
            ]
        );
        assert_eq!(file.get("A_KEY"), Some("a"));
    }

    #[test]
    fn parses_comment_groups_in_order() {
        let file = parse(
            r#"{
                "START_BUTTON": "Start",
                "This is a comment that groups a subset of translations": {
                    "DOWNLOAD_FILE": "Download file",
                    "DELETE_FILE": "Delete file"
                },
                "CANCEL_BUTTON": "Cancel"
            }"#,
        );

        let group = vec!["This is a comment that groups a subset of translations".to_string()];
        assert_eq!(
            file.entries,
            vec![
                Entry {
                    key: "START_BUTTON".into(),
                    value: "Start".into(),
                    group: Vec::new()
                },
                Entry {
                    key: "DOWNLOAD_FILE".into(),
                    value: "Download file".into(),
                    group: group.clone()
                },
                Entry {
                    key: "DELETE_FILE".into(),
                    value: "Delete file".into(),
                    group
                },
                Entry {
                    key: "CANCEL_BUTTON".into(),
                    value: "Cancel".into(),
                    group: Vec::new()
                },
            ]
        );
        assert_eq!(file.get("DOWNLOAD_FILE"), Some("Download file"));
    }

    #[test]
    fn parses_nested_comment_groups() {
        let file = parse(
            r#"{
                "Files": {
                    "Actions": {
                        "DOWNLOAD_FILE": "Download file"
                    }
                }
            }"#,
        );

        assert_eq!(
            file.entries,
            vec![Entry {
                key: "DOWNLOAD_FILE".into(),
                value: "Download file".into(),
                group: vec!["Files".into(), "Actions".into()]
            }]
        );
    }

    #[test]
    fn empty_and_empty_object_are_valid() {
        assert!(parse("").entries.is_empty());
        assert!(parse("   \n").entries.is_empty());
        assert!(parse("{}").entries.is_empty());
        assert!(parse(r#"{"Empty group":{}}"#).entries.is_empty());
    }

    #[test]
    fn rejects_non_string_and_non_object_values() {
        for text in [
            r#"{"A":["B"]}"#,
            r#"{"A":1}"#,
            r#"{"A":true}"#,
            r#"{"A":null}"#,
            r#"{"A":{"B":1}}"#,
            r#"{"A":{"B":["C"]}}"#,
            r#"[]"#,
            r#""text""#,
        ] {
            assert!(
                parse_translation_json(text).is_err(),
                "expected rejection: {text}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_keys() {
        let err = parse_translation_json(r#"{"A":"1","A":"2"}"#).unwrap_err();
        assert!(err.message.contains("duplicate key \"A\""));
        assert_eq!(err.duplicate_keys(), vec!["A".to_string()]);
    }

    #[test]
    fn rejects_duplicate_keys_inside_groups() {
        let err = parse_translation_json(r#"{"Group":{"A":"1","A":"2"}}"#).unwrap_err();
        assert!(err.message.contains("duplicate key \"A\""));
        assert_eq!(err.duplicate_keys(), vec!["A".to_string()]);
    }

    #[test]
    fn rejects_duplicate_translation_keys_across_groups() {
        let err = parse_translation_json(r#"{"First":{"A":"1"},"Second":{"A":"2"}}"#).unwrap_err();
        assert!(err.message.contains("duplicate key \"A\""));
        assert_eq!(err.duplicate_keys(), vec!["A".to_string()]);
    }

    #[test]
    fn invalid_json_reports_line_and_column() {
        let err = parse_translation_json("{\n  \"A\": \"x\",\n  bad\n}").unwrap_err();
        assert!(err.line.is_some());
        assert!(err.column.is_some());
    }

    #[test]
    fn serializes_two_space_utf8_with_trailing_newline() {
        let file = parse(r#"{"GREETING":"Hei ä","SECOND":"two"}"#);
        let text = file.to_json_string().unwrap();
        assert_eq!(
            text,
            "{\n  \"GREETING\": \"Hei ä\",\n  \"SECOND\": \"two\"\n}\n"
        );
        assert!(!text.contains("\\u00e4"));
        assert!(!text.starts_with('\u{feff}'));
    }

    #[test]
    fn serializes_comment_groups_in_place() {
        let file = parse(
            r#"{
                "START_BUTTON": "Start",
                "This is a comment that groups a subset of translations": {
                    "DOWNLOAD_FILE": "Download file",
                    "DELETE_FILE": "Delete file"
                },
                "CANCEL_BUTTON": "Cancel"
            }"#,
        );
        let text = file.to_json_string().unwrap();
        assert_eq!(
            text,
            "{\n  \"START_BUTTON\": \"Start\",\n  \"This is a comment that groups a subset of translations\": {\n    \"DOWNLOAD_FILE\": \"Download file\",\n    \"DELETE_FILE\": \"Delete file\"\n  },\n  \"CANCEL_BUTTON\": \"Cancel\"\n}\n"
        );
    }

    #[test]
    fn serializes_nested_and_empty_comment_groups() {
        let file = parse(r#"{"A":{"Empty":{},"B":{"C":"c"}}}"#);
        assert_eq!(
            file.to_json_string().unwrap(),
            "{\n  \"A\": {\n    \"Empty\": {},\n    \"B\": {\n      \"C\": \"c\"\n    }\n  }\n}\n"
        );
    }

    #[test]
    fn from_entries_rebuilds_comment_groups() {
        let file = TranslationFile::from_entries(vec![
            Entry {
                key: "START_BUTTON".into(),
                value: "Start".into(),
                group: Vec::new(),
            },
            Entry {
                key: "DOWNLOAD_FILE".into(),
                value: "Download file".into(),
                group: vec!["Files".into()],
            },
        ]);
        assert_eq!(
            file.to_json_string().unwrap(),
            "{\n  \"START_BUTTON\": \"Start\",\n  \"Files\": {\n    \"DOWNLOAD_FILE\": \"Download file\"\n  }\n}\n"
        );
    }

    #[test]
    fn saves_grouped_key_without_losing_its_comment() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(
            &path,
            "{\n  \"START_BUTTON\": \"Start\",\n  \"Files\": {\n    \"DOWNLOAD_FILE\": \"Download file\"\n  },\n  \"CANCEL_BUTTON\": \"Cancel\"\n}\n",
        )
        .unwrap();

        let outcome = save_translation(&path, "DOWNLOAD_FILE", "Save file").unwrap();
        assert!(!outcome.appended);

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"START_BUTTON\": \"Start\",\n  \"Files\": {\n    \"DOWNLOAD_FILE\": \"Save file\"\n  },\n  \"CANCEL_BUTTON\": \"Cancel\"\n}\n"
        );
    }

    #[test]
    fn appends_new_key_at_top_level_of_grouped_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(
            &path,
            "{\n  \"Files\": {\n    \"DOWNLOAD_FILE\": \"Download file\"\n  }\n}\n",
        )
        .unwrap();

        let outcome = save_translation(&path, "NEW_KEY", "New value").unwrap();
        assert!(outcome.appended);

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"Files\": {\n    \"DOWNLOAD_FILE\": \"Download file\"\n  },\n  \"NEW_KEY\": \"New value\"\n}\n"
        );
    }

    #[test]
    fn saves_only_the_affected_key_and_preserves_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(&path, "{\n  \"Z_KEY\": \"z\",\n  \"A_KEY\": \"a\"\n}\n").unwrap();

        // Simulate an external edit between load and save.
        fs::write(
            &path,
            "{\n  \"Z_KEY\": \"z\",\n  \"A_KEY\": \"a\",\n  \"EXTERNAL\": \"kept\"\n}\n",
        )
        .unwrap();

        let outcome = save_translation(&path, "A_KEY", "changed").unwrap();
        assert!(!outcome.appended);

        let saved = fs::read_to_string(&path).unwrap();
        assert_eq!(
            saved,
            "{\n  \"Z_KEY\": \"z\",\n  \"A_KEY\": \"changed\",\n  \"EXTERNAL\": \"kept\"\n}\n"
        );
        assert_eq!(
            fs::read_dir(dir.path())
                .unwrap()
                .filter_map(Result::ok)
                .count(),
            1,
            "temporary file should be gone"
        );
    }

    #[test]
    fn appends_missing_key_at_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fi.json");
        fs::write(&path, "{\n  \"A\": \"a\"\n}\n").unwrap();

        let outcome = save_translation(&path, "B", "b").unwrap();
        assert!(outcome.appended);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"A\": \"a\",\n  \"B\": \"b\"\n}\n"
        );
    }

    #[test]
    fn append_key_refuses_existing_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(&path, "{\n  \"A\": \"a\"\n}\n").unwrap();
        assert!(matches!(
            append_key(&path, "A", "other"),
            Err(SaveError::DuplicateKey(_))
        ));
    }

    #[test]
    fn refuses_to_save_when_file_became_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(&path, "{\n  \"A\": \"a\"\n}\n").unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert!(save_translation(&path, "A", "b").is_err());
    }

    #[test]
    fn diff_reports_missing_and_extra_in_order() {
        let source = parse(r#"{"A":"a","B":"b","C":"c"}"#);
        let target = parse(r#"{"B":"b","C":"c","D":"d","E":"e"}"#);
        let diff = diff_entries(&source.entries, &target.entries);
        assert_eq!(diff.missing, vec!["A".to_string()]);
        assert_eq!(diff.extra, vec!["D".to_string(), "E".to_string()]);
    }

    #[test]
    fn load_file_handles_missing_and_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope.json");
        assert_eq!(load_file(&missing).status, FileStatus::Missing);

        let invalid = dir.path().join("bad.json");
        fs::write(&invalid, "{").unwrap();
        let loaded = load_file(&invalid);
        assert_eq!(loaded.status, FileStatus::Invalid);
        assert!(loaded.line.is_some());
    }

    #[test]
    fn load_file_marks_duplicate_keys_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dupes.json");
        fs::write(&path, "{\n  \"A\": \"one\",\n  \"A\": \"two\"\n}\n").unwrap();
        let loaded = load_file(&path);
        assert_eq!(loaded.status, FileStatus::Invalid);
        assert_eq!(loaded.duplicate_keys, vec!["A".to_string()]);
        assert!(loaded.line.is_some());
    }

    #[test]
    fn load_file_strips_bom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bom.json");
        fs::write(&path, "\u{feff}{\"A\":\"a\"}").unwrap();
        let loaded = load_file(&path);
        assert_eq!(loaded.status, FileStatus::Ok);
        assert_eq!(loaded.entries[0].key, "A");
    }

    #[test]
    fn cache_reuses_unchanged_file_and_reloads_after_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(&path, "{\"A\":\"a\"}").unwrap();

        let cache = FileCache::new();
        let first = cache.load(&path);
        assert_eq!(first.entries[0].value, "a");

        let second = cache.load(&path);
        assert!(std::sync::Arc::ptr_eq(&first, &second));

        // A different length guarantees a stamp change even on filesystems
        // with coarse modification-time resolution.
        fs::write(&path, "{\"A\":\"bb\"}").unwrap();
        let third = cache.load(&path);
        assert_eq!(third.entries[0].value, "bb");
        assert!(!std::sync::Arc::ptr_eq(&second, &third));
    }

    #[test]
    fn cache_store_serves_written_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(&path, "{\"A\":\"a\"}").unwrap();

        let cache = FileCache::new();
        let mut file = parse("{\"A\":\"a\"}");
        file.set("A", "cached");
        cache.store(&path, file);

        // The on-disk value is still "a"; the cache must serve "cached".
        let loaded = cache.load(&path);
        assert_eq!(loaded.entries[0].value, "cached");
    }

    #[test]
    fn cache_reports_removed_file_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("en.json");
        fs::write(&path, "{\"A\":\"a\"}").unwrap();

        let cache = FileCache::new();
        assert_eq!(cache.load(&path).status, FileStatus::Ok);
        fs::remove_file(&path).unwrap();
        assert_eq!(cache.load(&path).status, FileStatus::Missing);
    }

    #[test]
    fn atomic_write_replaces_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        fs::write(&path, "old").unwrap();
        atomic_write(&path, "new").unwrap();
        let mut content = String::new();
        fs::File::open(&path)
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        assert_eq!(content, "new");
    }
}
