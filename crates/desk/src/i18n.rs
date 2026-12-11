//! Japanese and English. Every word the shell shows comes in both, and so does every word a
//! plugin shows: write both at the call site, `tr("保存", "Save")`.
//!
//! The language in use belongs to the UI thread, which is where everything is drawn: the shell
//! sets it from the settings before each frame. Text made on another thread (a plugin's
//! background work) should be made on the UI thread when it arrives, or carry both languages.

use std::cell::Cell;

use serde::{Deserialize, Serialize};

/// A language the apps speak.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ja,
    En,
}

impl Lang {
    /// The system's: Japanese on a Japanese system, English anywhere else.
    pub fn system() -> Lang {
        // Asked once: the settings ask every frame.
        static SYSTEM: std::sync::OnceLock<Lang> = std::sync::OnceLock::new();
        *SYSTEM.get_or_init(|| match sys_locale::get_locale() {
            Some(locale) if locale.to_ascii_lowercase().starts_with("ja") => Lang::Ja,
            _ => Lang::En,
        })
    }

    /// One of the two, by this language.
    pub fn pick<'a>(self, ja: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Ja => ja,
            Lang::En => en,
        }
    }
}

/// What the user chose in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguageChoice {
    /// The system's language.
    #[default]
    Auto,
    Ja,
    En,
}

impl LanguageChoice {
    pub const ALL: [LanguageChoice; 3] = [Self::Auto, Self::Ja, Self::En];

    pub fn lang(self) -> Lang {
        match self {
            Self::Auto => Lang::system(),
            Self::Ja => Lang::Ja,
            Self::En => Lang::En,
        }
    }

    /// Shown in the language it names, so it can be found whatever is in use.
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => tr("システムに合わせる", "Same as the system"),
            Self::Ja => "日本語",
            Self::En => "English",
        }
    }
}

thread_local! {
    static CURRENT: Cell<Lang> = Cell::new(Lang::system());
}

/// The language in use on this thread.
pub fn lang() -> Lang {
    CURRENT.with(Cell::get)
}

/// Switch this thread's language. The shell does it from the settings; tests do it directly.
pub fn set_lang(lang: Lang) {
    CURRENT.with(|c| c.set(lang));
}

/// The text in the language in use.
pub fn tr<'a>(ja: &'a str, en: &'a str) -> &'a str {
    lang().pick(ja, en)
}

/// [`tr`] for text with values in it: `trf(format!("{n} 件"), format!("{n} items"))`.
pub fn trf(ja: String, en: String) -> String {
    match lang() {
        Lang::Ja => ja,
        Lang::En => en,
    }
}

/// The shell's own menus, by the name commands use in [`crate::CommandSpec::menu`].
const MENUS: &[(&str, &str, &str)] = &[
    ("File", "ファイル", "File"),
    ("Edit", "編集", "Edit"),
    ("View", "表示", "View"),
    ("Tools", "ツール", "Tools"),
    ("Window", "ウィンドウ", "Window"),
    ("Help", "ヘルプ", "Help"),
];

/// How a menu is shown: the shell's own in the language in use, a plugin's as the plugin
/// names it in [`crate::Plugin::menu_titles`], anything else as it is written.
pub fn menu_title(name: &str, extra: &[MenuTitle]) -> String {
    if let Some((_, ja, en)) = MENUS.iter().find(|(key, _, _)| *key == name) {
        return tr(ja, en).to_string();
    }
    match extra.iter().find(|m| m.key == name) {
        Some(m) => tr(m.ja, m.en).to_string(),
        None => name.to_string(),
    }
}

/// A plugin's own menu, in both languages ([`crate::Plugin::menu_titles`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuTitle {
    /// The name commands use in [`crate::CommandSpec::menu`] (one level of the path).
    pub key: &'static str,
    pub ja: &'static str,
    pub en: &'static str,
}

/// A text an app hands the shell in both languages, shown in the one in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    pub ja: &'static str,
    pub en: &'static str,
}

impl Words {
    pub const fn new(ja: &'static str, en: &'static str) -> Self {
        Self { ja, en }
    }

    /// The text in the language in use.
    pub fn text(&self) -> &'static str {
        tr(self.ja, self.en)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_follows_the_switch_on_this_thread_only() {
        set_lang(Lang::Ja);
        assert_eq!(tr("保存", "Save"), "保存");
        set_lang(Lang::En);
        assert_eq!(tr("保存", "Save"), "Save");
        let other = std::thread::spawn(|| {
            set_lang(Lang::Ja);
            tr("保存", "Save").to_string()
        })
        .join()
        .unwrap();
        assert_eq!(other, "保存");
        assert_eq!(tr("保存", "Save"), "Save");
    }

    #[test]
    fn menus_show_in_the_language_in_use() {
        let own = [MenuTitle {
            key: "Log",
            ja: "ログ",
            en: "Log",
        }];
        set_lang(Lang::Ja);
        assert_eq!(menu_title("File", &own), "ファイル");
        assert_eq!(menu_title("Log", &own), "ログ");
        assert_eq!(menu_title("Format", &own), "Format");
        set_lang(Lang::En);
        assert_eq!(menu_title("Help", &own), "Help");
    }

    #[test]
    fn the_choice_is_kept_in_lowercase() {
        assert_eq!(
            serde_json::to_string(&LanguageChoice::Ja).unwrap(),
            "\"ja\""
        );
        assert_eq!(
            serde_json::from_str::<LanguageChoice>("\"auto\"").unwrap(),
            LanguageChoice::Auto
        );
    }
}
