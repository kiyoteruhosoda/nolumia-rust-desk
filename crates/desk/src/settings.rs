//! The shell's settings file. Plugins keep theirs in `plugin_state`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::{LanguageChoice, tr};

pub const MAX_RECENT: usize = 15;
pub const MIN_FONT_SIZE: f32 = 8.0;
pub const MAX_FONT_SIZE: f32 = 32.0;
pub const DEFAULT_FONT_SIZE: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 3] = [Self::System, Self::Dark, Self::Light];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => tr("システムに合わせる", "Same as the system"),
            Self::Dark => tr("ダーク", "Dark"),
            Self::Light => tr("ライト", "Light"),
        }
    }

    pub fn preference(self) -> eframe::egui::ThemePreference {
        use eframe::egui::ThemePreference as P;
        match self {
            Self::System => P::System,
            Self::Dark => P::Dark,
            Self::Light => P::Light,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontSetting {
    /// Consolas and Segoe UI, as in VS Code.
    #[default]
    Vscode,
    /// Iosevka, built in.
    Bundled,
}

impl FontSetting {
    pub const ALL: [FontSetting; 2] = [Self::Vscode, Self::Bundled];

    pub fn label(self) -> &'static str {
        match self {
            Self::Vscode => tr(
                "Consolas / Segoe UI（VS Code と同じ）",
                "Consolas / Segoe UI (as in VS Code)",
            ),
            Self::Bundled => tr("Iosevka（組み込み）", "Iosevka (built in)"),
        }
    }

    pub fn choice(self) -> nolumia_desk_ui::FontChoice {
        match self {
            Self::Vscode => nolumia_desk_ui::FontChoice::VsCode,
            Self::Bundled => nolumia_desk_ui::FontChoice::Bundled,
        }
    }
}

/// Which characters that are normally invisible to draw, in every kind of document. Kept in
/// the settings file beside the other settings, as before it was a struct of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(clippy::struct_excessive_bools, reason = "legacy")]
pub struct ShownChars {
    /// Spaces and tabs.
    pub show_whitespace: bool,
    /// Line endings.
    pub show_line_endings: bool,
    /// Control characters.
    pub show_control_chars: bool,
    /// Bytes that are not valid text.
    pub show_invalid_bytes: bool,
}

impl Default for ShownChars {
    fn default() -> Self {
        Self {
            show_whitespace: false,
            show_line_endings: false,
            show_control_chars: false,
            show_invalid_bytes: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// The language of everything the app shows.
    pub language: LanguageChoice,
    pub font: FontSetting,
    pub font_size: f32,
    #[serde(flatten)]
    pub shown: ShownChars,
    pub window_size: (f32, f32),
    pub recent_files: Vec<PathBuf>,
    pub reopen_tabs: bool,
    pub open_tabs: Vec<PathBuf>,
    /// Plugins the user changed from their default, id → on.
    pub plugin_enabled: BTreeMap<String, bool>,
    pub plugin_state: BTreeMap<String, serde_json::Value>,
    /// The row of command buttons under the menus.
    pub show_toolbar: bool,
    /// Toolbar buttons the user showed or hid, command id → shown. A
    /// command not listed follows its own default.
    pub toolbar: BTreeMap<String, bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            language: LanguageChoice::Auto,
            font: FontSetting::default(),
            font_size: DEFAULT_FONT_SIZE,
            shown: ShownChars::default(),
            window_size: (1200.0, 800.0),
            recent_files: Vec::new(),
            reopen_tabs: true,
            open_tabs: Vec::new(),
            plugin_enabled: BTreeMap::new(),
            plugin_state: BTreeMap::new(),
            show_toolbar: true,
            toolbar: BTreeMap::new(),
        }
    }
}

/// What the user picks in the View menu and the Settings window: kept on disk
/// as soon as it changes, not only when the app closes normally.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choices {
    theme: ThemeChoice,
    language: LanguageChoice,
    font: FontSetting,
    font_size: f32,
    display: crate::plugin::Display,
    reopen_tabs: bool,
}

impl Settings {
    pub fn choices(&self) -> Choices {
        Choices {
            theme: self.theme,
            language: self.language,
            font: self.font,
            font_size: self.font_size,
            display: self.display(),
            reopen_tabs: self.reopen_tabs,
        }
    }

    pub fn display(&self) -> crate::plugin::Display {
        crate::plugin::Display {
            whitespace: self.shown.show_whitespace,
            line_endings: self.shown.show_line_endings,
            control_chars: self.shown.show_control_chars,
            invalid_bytes: self.shown.show_invalid_bytes,
        }
    }

    /// A missing or broken file is not an error worth stopping for: the app
    /// starts with defaults and the next save replaces it.
    pub fn load(path: &Path) -> Self {
        let mut settings: Settings = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        settings.font_size = if settings.font_size.is_finite() {
            settings.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
        } else {
            DEFAULT_FONT_SIZE
        };
        settings.window_size.0 = settings.window_size.0.clamp(480.0, 10_000.0);
        settings.window_size.1 = settings.window_size.1.clamp(320.0, 10_000.0);
        settings
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        // Write beside it and rename, so a crash cannot leave half a file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)
    }

    pub fn remember_recent(&mut self, path: &Path) {
        self.recent_files.retain(|p| p != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(MAX_RECENT);
    }
}

/// The shell's settings file. Named apart from `settings.json`, which the log
/// viewer has used for its own document since before there was a shell.
pub fn settings_path(app_name: &str) -> PathBuf {
    config_dir(app_name).join("shell.json")
}

/// Where an app keeps its files: `%APPDATA%\<app>` on Windows.
pub fn config_dir(app_name: &str) -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join(app_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip_and_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("desk-shell-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut s = Settings {
            theme: ThemeChoice::Light,
            font_size: 18.0,
            ..Settings::default()
        };
        s.plugin_enabled.insert("x".into(), false);
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);

        std::fs::write(&path, b"{ not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_keeps_its_shape_and_an_old_file_reads() {
        let s = Settings::default();
        let json = serde_json::to_value(&s).unwrap();
        // The characters shown sit beside the rest, as they always have.
        assert_eq!(json["show_invalid_bytes"], serde_json::json!(true));
        assert_eq!(json["language"], serde_json::json!("auto"));
        let old: Settings =
            serde_json::from_str(r#"{"theme":"dark","show_whitespace":true}"#).unwrap();
        assert_eq!(old.theme, ThemeChoice::Dark);
        assert!(old.shown.show_whitespace);
        assert!(old.shown.show_invalid_bytes);
        assert_eq!(old.language, LanguageChoice::Auto);
    }

    #[test]
    fn a_hand_edited_font_size_is_clamped() {
        let dir = std::env::temp_dir().join(format!("desk-shell-f-{}", std::process::id()));
        let path = dir.join("settings.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, br#"{"font_size": 900.0}"#).unwrap();
        assert_eq!(Settings::load(&path).font_size, MAX_FONT_SIZE);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recents_move_to_the_front_without_duplicates() {
        let mut s = Settings::default();
        for i in 0..(MAX_RECENT + 2) {
            s.remember_recent(Path::new(&format!("/f{i}")));
        }
        assert_eq!(s.recent_files.len(), MAX_RECENT);
        s.remember_recent(Path::new("/f5"));
        assert_eq!(s.recent_files[0], Path::new("/f5"));
        assert_eq!(
            s.recent_files
                .iter()
                .filter(|p| *p == Path::new("/f5"))
                .count(),
            1
        );
    }
}
