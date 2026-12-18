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
    pub editor: EditorSettings,
    pub appearance: AppearanceSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorSettings {
    pub font_size: f32,
    pub auto_close: bool,
    pub auto_save: bool,
}

impl EditorSettings {
    /// The smallest editor font size the settings slider allows.
    pub const MIN_FONT_SIZE: f32 = 9.0;

    /// The largest editor font size the settings slider allows.
    pub const MAX_FONT_SIZE: f32 = 24.0;

    /// The font size used when none is configured.
    pub const DEFAULT_FONT_SIZE: f32 = 13.0;

    /// Clamp `size` to the range the editor and its slider support.
    ///
    /// `NaN` cannot come from the settings file, but treating it as the
    /// default keeps a corrupt value from reaching egui.
    pub fn clamp_font_size(size: f32) -> f32 {
        if size.is_nan() {
            Self::DEFAULT_FONT_SIZE
        } else {
            size.clamp(Self::MIN_FONT_SIZE, Self::MAX_FONT_SIZE)
        }
    }
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            font_size: Self::DEFAULT_FONT_SIZE,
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

impl AppearanceSettings {
    /// The smallest UI scale the zoom controls and settings slider allow.
    pub const MIN_UI_SCALE: f32 = 0.75;

    /// The largest UI scale the zoom controls and settings slider allow.
    pub const MAX_UI_SCALE: f32 = 2.0;

    /// Clamp `scale` to the supported UI-scale range.
    ///
    /// `NaN` cannot come from the settings file, but treating it as the default
    /// keeps a corrupt in-memory value from propagating into egui.
    pub fn clamp_ui_scale(scale: f32) -> f32 {
        if scale.is_nan() {
            1.0
        } else {
            scale.clamp(Self::MIN_UI_SCALE, Self::MAX_UI_SCALE)
        }
    }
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
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(mut settings) => {
                    settings.appearance.ui_scale =
                        AppearanceSettings::clamp_ui_scale(settings.appearance.ui_scale);
                    settings.editor.font_size =
                        EditorSettings::clamp_font_size(settings.editor.font_size);
                    (settings, None)
                }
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
        settings.editor.font_size = 15.0;
        settings.editor.auto_save = true;
        settings.appearance.ui_scale = 1.25;

        let json = serde_json::to_string(&settings).expect("serialize");
        let loaded: Settings = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(loaded.editor.font_size, 15.0);
        assert!(loaded.editor.auto_save);
        assert!(loaded.editor.auto_close);
        assert_eq!(loaded.appearance.ui_scale, 1.25);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let loaded: Settings =
            serde_json::from_str(r#"{ "editor": { "font_size": 18.0 } }"#).expect("deserialize");

        assert_eq!(loaded.editor.font_size, 18.0);
        // Not in the file: the defaults apply.
        assert_eq!(loaded.appearance.ui_scale, 1.0);
        assert!(loaded.editor.auto_close);
        assert_eq!(loaded.appearance.ui_scale, 1.0);
    }

    #[test]
    fn empty_object_is_all_defaults() {
        let loaded: Settings = serde_json::from_str("{}").expect("deserialize");
        assert_eq!(loaded.editor.font_size, 13.0);
    }

    #[test]
    fn font_size_is_clamped_to_the_supported_range() {
        assert_eq!(
            EditorSettings::clamp_font_size(0.0),
            EditorSettings::MIN_FONT_SIZE
        );
        assert_eq!(
            EditorSettings::clamp_font_size(100.0),
            EditorSettings::MAX_FONT_SIZE
        );
        assert_eq!(EditorSettings::clamp_font_size(15.0), 15.0);
        assert_eq!(
            EditorSettings::clamp_font_size(f32::NAN),
            EditorSettings::DEFAULT_FONT_SIZE
        );
    }

    #[test]
    fn ui_scale_is_clamped_to_the_supported_range() {
        assert_eq!(
            AppearanceSettings::clamp_ui_scale(0.1),
            AppearanceSettings::MIN_UI_SCALE
        );
        assert_eq!(
            AppearanceSettings::clamp_ui_scale(3.0),
            AppearanceSettings::MAX_UI_SCALE
        );
        assert_eq!(AppearanceSettings::clamp_ui_scale(1.25), 1.25);
        assert_eq!(AppearanceSettings::clamp_ui_scale(f32::NAN), 1.0);
    }
}
