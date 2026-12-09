use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::Manager;
use tauri_plugin_store::{Store, StoreBuilder};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedFile {
    pub path: String,
    pub language_code: String,
    pub flag_country_code: String,
}

pub const DEFAULT_PAGE_SIZE: u32 = 100;
pub const MAX_PAGE_SIZE: u32 = 100_000;

fn default_page_size() -> u32 {
    DEFAULT_PAGE_SIZE
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub linked_files: Vec<LinkedFile>,
    #[serde(default)]
    pub source_path: Option<String>,
    #[serde(default)]
    pub contact_email: Option<String>,
    /// Number of translation rows shown per page. `0` disables pagination.
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            linked_files: Vec::new(),
            source_path: None,
            contact_email: None,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

pub struct SettingsHandle {
    pub settings: Settings,
    pub store: Arc<Store<tauri::Wry>>,
    pub load_warning: Option<String>,
}

pub fn load(app: &tauri::AppHandle) -> Result<SettingsHandle, String> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Could not resolve app config directory: {e}"))?;
    let path = config_dir.join("settings.json");
    let store = StoreBuilder::new(app, &path)
        .build()
        .map_err(|e| format!("Could not open settings store: {e}"))?;

    let mut load_warning = None;
    let settings = match store.get("settings") {
        Some(value) => match serde_json::from_value::<Settings>(value) {
            Ok(settings) => settings,
            Err(err) => {
                load_warning = Some(format!(
                    "settings.json could not be read ({err}); starting with empty settings"
                ));
                Settings::default()
            }
        },
        None => Settings::default(),
    };

    Ok(SettingsHandle {
        settings: sanitize(settings),
        store,
        load_warning,
    })
}

pub fn save(store: &Store<tauri::Wry>, settings: &Settings) -> Result<(), String> {
    let value =
        serde_json::to_value(settings).map_err(|e| format!("Could not serialize settings: {e}"))?;
    store.set("settings", value);
    store
        .save()
        .map_err(|e| format!("Could not save settings: {e}"))
}

pub fn sanitize(mut settings: Settings) -> Settings {
    settings
        .linked_files
        .retain(|file| !file.path.trim().is_empty());
    for file in &mut settings.linked_files {
        file.path = file.path.trim().to_string();
        file.language_code = file.language_code.trim().to_lowercase();
        file.flag_country_code = file.flag_country_code.trim().to_lowercase();
        if file.flag_country_code.is_empty() {
            file.flag_country_code = default_flag(&file.language_code).to_string();
        }
    }

    let source_exists = settings.source_path.as_ref().is_some_and(|source| {
        settings
            .linked_files
            .iter()
            .any(|file| &file.path == source)
    });
    if !source_exists {
        settings.source_path = settings.linked_files.first().map(|file| file.path.clone());
    }

    settings.contact_email = settings
        .contact_email
        .map(|email| email.trim().to_string())
        .filter(|email| !email.is_empty());

    // `0` means pagination is disabled; any other value is capped to a sane maximum.
    settings.page_size = settings.page_size.min(MAX_PAGE_SIZE);

    settings
}

pub fn normalize_email(input: Option<String>) -> Result<Option<String>, String> {
    let Some(email) = input
        .map(|email| email.trim().to_string())
        .filter(|email| !email.is_empty())
    else {
        return Ok(None);
    };

    let Some((local, domain)) = email.split_once('@') else {
        return Err("Enter a valid contact email address".to_string());
    };
    if local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return Err("Enter a valid contact email address".to_string());
    }
    if email.contains(char::is_whitespace) {
        return Err("Contact email must not contain spaces".to_string());
    }
    Ok(Some(email))
}

pub fn default_flag(language_code: &str) -> &'static str {
    match language_code {
        "aa" => "et",
        "ab" => "ge",
        "af" => "za",
        "ak" => "gh",
        "am" => "et",
        "an" => "es",
        "ar" => "sa",
        "as" => "in",
        "av" => "ru",
        "ay" => "bo",
        "az" => "az",
        "ba" => "ru",
        "be" => "by",
        "bg" => "bg",
        "bi" => "vu",
        "bm" => "ml",
        "bn" => "bd",
        "bo" => "cn",
        "br" => "fr",
        "bs" => "ba",
        "ca" => "es",
        "ce" => "ru",
        "ch" => "gu",
        "co" => "fr",
        "cr" => "ca",
        "cs" => "cz",
        "cu" => "bg",
        "cv" => "ru",
        "cy" => "gb",
        "da" => "dk",
        "de" => "de",
        "dv" => "mv",
        "dz" => "bt",
        "ee" => "gh",
        "el" => "gr",
        "en" => "gb",
        "eo" => "un",
        "es" => "es",
        "et" => "ee",
        "eu" => "es",
        "fa" => "ir",
        "ff" => "sn",
        "fi" => "fi",
        "fj" => "fj",
        "fo" => "fo",
        "fr" => "fr",
        "fy" => "nl",
        "ga" => "ie",
        "gd" => "gb",
        "gl" => "es",
        "gn" => "py",
        "gu" => "in",
        "gv" => "im",
        "ha" => "ng",
        "he" => "il",
        "hi" => "in",
        "ho" => "pg",
        "hr" => "hr",
        "ht" => "ht",
        "hu" => "hu",
        "hy" => "am",
        "hz" => "na",
        "ia" => "un",
        "id" => "id",
        "ie" => "un",
        "ig" => "ng",
        "ii" => "cn",
        "ik" => "us",
        "io" => "un",
        "is" => "is",
        "it" => "it",
        "iu" => "ca",
        "ja" => "jp",
        "jv" => "id",
        "ka" => "ge",
        "kg" => "cd",
        "ki" => "ke",
        "kj" => "na",
        "kk" => "kz",
        "kl" => "gl",
        "km" => "kh",
        "kn" => "in",
        "ko" => "kr",
        "kr" => "ng",
        "ks" => "in",
        "ku" => "iq",
        "kv" => "ru",
        "kw" => "gb",
        "ky" => "kg",
        "la" => "va",
        "lb" => "lu",
        "lg" => "ug",
        "li" => "nl",
        "ln" => "cd",
        "lo" => "la",
        "lt" => "lt",
        "lu" => "cd",
        "lv" => "lv",
        "mg" => "mg",
        "mh" => "mh",
        "mi" => "nz",
        "mk" => "mk",
        "ml" => "in",
        "mn" => "mn",
        "mr" => "in",
        "ms" => "my",
        "mt" => "mt",
        "my" => "mm",
        "na" => "nr",
        "nb" => "no",
        "nd" => "zw",
        "ne" => "np",
        "ng" => "na",
        "nl" => "nl",
        "nn" => "no",
        "no" => "no",
        "nr" => "za",
        "nv" => "us",
        "ny" => "mw",
        "oc" => "fr",
        "oj" => "ca",
        "om" => "et",
        "or" => "in",
        "os" => "ge",
        "pa" => "in",
        "pi" => "in",
        "pl" => "pl",
        "ps" => "af",
        "pt" => "pt",
        "qu" => "pe",
        "rm" => "ch",
        "rn" => "bi",
        "ro" => "ro",
        "ru" => "ru",
        "rw" => "rw",
        "sa" => "in",
        "sc" => "it",
        "sd" => "pk",
        "se" => "no",
        "sg" => "cf",
        "si" => "lk",
        "sk" => "sk",
        "sl" => "si",
        "sm" => "ws",
        "sn" => "zw",
        "so" => "so",
        "sq" => "al",
        "sr" => "rs",
        "ss" => "sz",
        "st" => "ls",
        "su" => "id",
        "sv" => "se",
        "sw" => "ke",
        "ta" => "in",
        "te" => "in",
        "tg" => "tj",
        "th" => "th",
        "ti" => "er",
        "tk" => "tm",
        "tl" => "ph",
        "tn" => "bw",
        "to" => "to",
        "tr" => "tr",
        "ts" => "za",
        "tt" => "ru",
        "tw" => "gh",
        "ty" => "pf",
        "ug" => "cn",
        "uk" => "ua",
        "ur" => "pk",
        "uz" => "uz",
        "ve" => "za",
        "vi" => "vn",
        "vo" => "un",
        "wa" => "be",
        "wo" => "sn",
        "xh" => "za",
        "yi" => "il",
        "yo" => "ng",
        "za" => "cn",
        "zh" => "cn",
        "zu" => "za",
        _ => "un",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_fixes_source_and_flag() {
        let settings = sanitize(Settings {
            linked_files: vec![LinkedFile {
                path: " /tmp/en.json ".into(),
                language_code: "EN".into(),
                flag_country_code: "".into(),
            }],
            source_path: Some("/missing.json".into()),
            contact_email: Some("  ".into()),
            page_size: 500,
        });
        assert_eq!(settings.linked_files[0].path, "/tmp/en.json");
        assert_eq!(settings.linked_files[0].language_code, "en");
        assert_eq!(settings.linked_files[0].flag_country_code, "gb");
        assert_eq!(settings.source_path.as_deref(), Some("/tmp/en.json"));
        assert!(settings.contact_email.is_none());
        assert_eq!(settings.page_size, 500);
    }

    #[test]
    fn settings_default_page_size_is_100() {
        assert_eq!(Settings::default().page_size, DEFAULT_PAGE_SIZE);
        assert_eq!(DEFAULT_PAGE_SIZE, 100);

        let value = serde_json::json!({ "linkedFiles": [] });
        let settings: Settings = serde_json::from_value(value).unwrap();
        assert_eq!(settings.page_size, DEFAULT_PAGE_SIZE);
    }

    #[test]
    fn sanitize_keeps_disabled_pagination_and_caps_large_values() {
        let disabled = sanitize(Settings {
            page_size: 0,
            ..Settings::default()
        });
        assert_eq!(disabled.page_size, 0);

        let capped = sanitize(Settings {
            page_size: u32::MAX,
            ..Settings::default()
        });
        assert_eq!(capped.page_size, MAX_PAGE_SIZE);
    }

    #[test]
    fn validates_email() {
        assert_eq!(normalize_email(None).unwrap(), None);
        assert_eq!(
            normalize_email(Some(" a@b.com ".into())).unwrap(),
            Some("a@b.com".into())
        );
        assert!(normalize_email(Some("nope".into())).is_err());
        assert!(normalize_email(Some("a@b".into())).is_err());
        assert!(normalize_email(Some("a b@c.com".into())).is_err());
    }
}
