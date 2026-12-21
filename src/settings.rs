//! Persistent desktop settings (language and theme).
//!
//! Stored as JSON in the per-user configuration directory, so the choices
//! survive restarts, logouts and application updates:
//!
//! * Windows: `%APPDATA%\ScanX\config.json`
//! * Linux: `$XDG_CONFIG_HOME/scanx/config.json` (usually `~/.config/scanx/config.json`)
//! * any other OS: `~/Library/Application Support/ScanX/config.json` on macOS,
//!   `~/.config/scanx/config.json` elsewhere
//!
//! `SCANX_CONFIG_DIR` overrides the folder (tests, portable setups). Only stable
//! internal keys are written (`"ar"`, `"dark"`, `"eink_paper"`…), never the
//! localized labels shown in the interface, so changing the UI language can
//! never break loading. A missing or corrupted file falls back to the defaults.

use std::path::PathBuf;

use crate::i18n;
use crate::themes::ThemeKey;

const APP_DIR: &str = "ScanX";
const FILE_NAME: &str = "config.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Language code from [`i18n::LANGUAGES`] (for example `"en"`, `"ar"`).
    /// `None` means "not chosen yet" (the system locale is used on startup).
    pub language: Option<String>,
    /// Display profile; Light unless the user picked another one.
    pub theme: ThemeKey,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            theme: ThemeKey::Light,
        }
    }
}

fn non_empty(variable: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Folder that holds `config.json`, or `None` when no home/roaming folder is known.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = non_empty("SCANX_CONFIG_DIR") {
        return Some(dir);
    }
    if cfg!(target_os = "windows") {
        let base = non_empty("APPDATA").or_else(|| non_empty("LOCALAPPDATA"))?;
        return Some(base.join(APP_DIR));
    }
    if cfg!(target_os = "macos") {
        let home = non_empty("HOME")?;
        return Some(
            home.join("Library")
                .join("Application Support")
                .join(APP_DIR),
        );
    }
    let base =
        non_empty("XDG_CONFIG_HOME").or_else(|| non_empty("HOME").map(|h| h.join(".config")))?;
    Some(base.join("scanx"))
}

pub fn config_path() -> Option<PathBuf> {
    Some(config_dir()?.join(FILE_NAME))
}

impl Settings {
    /// Read the settings file. A missing, unreadable or corrupted file returns
    /// the defaults; unknown values (such as a localized label saved by an
    /// older build) are rejected field by field and replaced by their default.
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Settings::default();
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return Settings::default();
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Settings::default();
        };
        Settings::from_json(&value)
    }

    pub fn from_json(value: &serde_json::Value) -> Self {
        let language = value
            .get("language")
            .and_then(|field| field.as_str())
            .and_then(i18n::find_language)
            .map(|meta| meta.code.to_string());
        let theme = value
            .get("theme")
            .and_then(|field| field.as_str())
            .and_then(ThemeKey::from_key)
            .unwrap_or(ThemeKey::Light);
        Settings { language, theme }
    }

    pub fn to_json(&self) -> String {
        serde_json::json!({
            "language": self
                .language
                .clone()
                .unwrap_or_else(|| i18n::DEFAULT_LOCALE.to_string()),
            "theme": self.theme.key(),
        })
        .to_string()
    }

    /// Write `config.json`, creating the folder when needed. Returns `false`
    /// on any I/O error: settings are a convenience and must never stop ScanX.
    pub fn save(&self) -> bool {
        let Some(path) = config_path() else {
            return false;
        };
        if let Some(dir) = path.parent() {
            if std::fs::create_dir_all(dir).is_err() {
                return false;
            }
        }
        let mut text = self.to_json();
        text.push('\n');
        // Write-then-rename so a crash mid-write cannot truncate the settings.
        let temporary = path.with_extension("json.tmp");
        if std::fs::write(&temporary, &text).is_ok() && std::fs::rename(&temporary, &path).is_ok() {
            return true;
        }
        let _ = std::fs::remove_file(&temporary);
        std::fs::write(&path, &text).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SCANX_CONFIG_DIR` is process-wide: run the tests that set it one at a time.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn round_trip_uses_stable_keys() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
        let dir = std::env::temp_dir().join(format!("scanx-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("SCANX_CONFIG_DIR", &dir);
        let settings = Settings {
            language: Some("ar".to_string()),
            theme: ThemeKey::Dark,
        };
        assert!(settings.save());
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(text.contains("\"language\":\"ar\""), "{}", text);
        assert!(text.contains("\"theme\":\"dark\""), "{}", text);
        assert!(!text.contains("داكن"));
        assert_eq!(Settings::load(), settings);
        std::env::remove_var("SCANX_CONFIG_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_or_localized_values_fall_back() {
        // Localized labels saved by an older build are not valid keys.
        let value = serde_json::json!({ "language": "العربية (ar)", "theme": "داكن" });
        assert_eq!(Settings::from_json(&value), Settings::default());
        let value = serde_json::json!({ "language": "fr", "theme": "no-such-theme" });
        assert_eq!(
            Settings::from_json(&value),
            Settings {
                language: Some("fr".to_string()),
                theme: ThemeKey::Light
            }
        );
        let value = serde_json::json!({ "language": "AR", "theme": "eink_night" });
        assert_eq!(
            Settings::from_json(&value),
            Settings {
                language: Some("ar".to_string()),
                theme: ThemeKey::EinkNight
            }
        );
    }

    #[test]
    fn missing_file_is_default() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
        let dir = std::env::temp_dir().join(format!("scanx-missing-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("SCANX_CONFIG_DIR", &dir);
        assert_eq!(Settings::load(), Settings::default());
        std::env::remove_var("SCANX_CONFIG_DIR");
    }
}
