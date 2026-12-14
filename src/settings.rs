//! User settings, stored in `settings.json` in the user's config folder.
//!
//! Session state (the open project, panel visibility) lives in eframe's own
//! storage; this file only holds preferences the user sets in the Settings
//! window.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Every setting the app has, grouped by category.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub terminal: TerminalSettings,
    pub editor: EditorSettings,
    pub appearance: AppearanceSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    pub font_size: f32,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self { font_size: 13.0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorSettings {
    pub font_size: f32,
    pub auto_close: bool,
    pub auto_save: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            font_size: 13.0,
            auto_close: true,
            auto_save: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub ui_scale: f32,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self { ui_scale: 1.0 }
    }
}

impl Settings {
    /// Where the settings file lives.
    pub fn path() -> PathBuf {
        config_dir().join("settings.json")
    }

    /// Load the settings.
    ///
    /// A missing file means defaults. A broken file also means defaults, but
    /// the returned message tells the user what went wrong.
    pub fn load() -> (Self, Option<String>) {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(settings) => (settings, None),
                Err(err) => (
                    Self::default(),
                    Some(format!("Could not read {}: {err}", path.display())),
                ),
            },
            Err(_) => (Self::default(), None),
        }
    }

    /// Write the settings back to disk.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| format!("Could not encode settings: {err}"))?;
        std::fs::write(&path, json)
            .map_err(|err| format!("Could not write {}: {err}", path.display()))
    }
}

/// The per-user config folder for Closet.
fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Closet")
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Closet")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_json() {
        let mut settings = Settings::default();
        settings.terminal.font_size = 16.0;
        settings.editor.font_size = 15.0;
        settings.editor.auto_save = true;
        settings.appearance.ui_scale = 1.25;

        let json = serde_json::to_string(&settings).expect("serialize");
        let loaded: Settings = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(loaded.terminal.font_size, 16.0);
        assert_eq!(loaded.editor.font_size, 15.0);
        assert!(loaded.editor.auto_save);
        assert!(loaded.editor.auto_close);
        assert_eq!(loaded.appearance.ui_scale, 1.25);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let loaded: Settings =
            serde_json::from_str(r#"{ "terminal": { "font_size": 18.0 } }"#).expect("deserialize");

        assert_eq!(loaded.terminal.font_size, 18.0);
        // Not in the file: the defaults apply.
        assert_eq!(loaded.editor.font_size, 13.0);
        assert!(loaded.editor.auto_close);
        assert_eq!(loaded.appearance.ui_scale, 1.0);
    }

    #[test]
    fn empty_object_is_all_defaults() {
        let loaded: Settings = serde_json::from_str("{}").expect("deserialize");
        assert_eq!(loaded.terminal.font_size, 13.0);
        assert_eq!(loaded.editor.font_size, 13.0);
    }
}
