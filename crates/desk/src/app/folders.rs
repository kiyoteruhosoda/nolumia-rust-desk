//! Folder apps ([`Opens::Folders`]): every kind of document opens a folder, so
//! the shell speaks of folders and leaves out what only files have. Page apps
//! ([`Opens::Pages`]): no kind opens anything on disk, so what files and
//! folders have goes too.

use super::*;
use crate::plugin::{FolderWords, Opens};

/// The shell's commands that only mean something for files.
const FILE_ONLY: [&str; 8] = [
    "shell.new",
    "shell.save",
    "shell.save_as",
    "shell.save_all",
    "shell.show_whitespace",
    "shell.show_line_endings",
    "shell.show_control_chars",
    "shell.show_invalid_bytes",
];

/// What the first screen shows while no tab is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstScreen {
    pub heading: String,
    pub button: String,
    /// A line under the button, if any.
    pub hint: Option<String>,
    /// The heading of the recent list.
    pub recent: String,
}

/// The words of a folder app: `Some` when every enabled kind of document
/// opens folders (the first one's words), `None` for an app that opens files.
pub(super) fn folder_words(app: &ShellApp) -> Option<FolderWords> {
    let mut words = None;
    for i in (0..app.providers.len()).filter(|&i| app.provider_on(i)) {
        match app.providers[i].opens() {
            Opens::Files | Opens::Pages => return None,
            Opens::Folders(own) => {
                words.get_or_insert(own);
            }
        }
    }
    words
}

/// The shell's own commands as a folder app has them: no file-only commands,
/// Open picks folders under the app's name for it and is on the toolbar.
pub(super) fn adapt_commands(commands: &mut Vec<CommandSpec>, words: &FolderWords) {
    commands.retain(|c| !FILE_ONLY.contains(&c.id.as_str()));
    for command in commands.iter_mut() {
        match command.id.as_str() {
            "shell.open" => {
                command.title = words.open.text().to_string();
                command.on_toolbar = true;
            }
            // A folder is read again, not a file "from disk".
            "shell.reload" => command.title = tr("読み直す", "Reload").to_string(),
            _ => {}
        }
    }
}

/// Whether this is a page app: every enabled kind of document (one at least)
/// opens a page of the app's own.
pub(super) fn opens_pages(app: &ShellApp) -> bool {
    let mut kinds = (0..app.providers.len()).filter(|&i| app.provider_on(i));
    let mut any = false;
    let all = kinds.all(|i| {
        any = true;
        app.providers[i].opens() == Opens::Pages
    });
    any && all
}

/// The shell's commands that mean nothing in a page app.
const NOT_FOR_PAGES: [&str; 2] = ["shell.open", "shell.reload"];

/// The shell's own commands as a page app has them: nothing for files or
/// folders, and no command to show a panel or a sidebar nobody offers (or a
/// sidebar that holds the tabs, which stays).
pub(super) fn adapt_commands_for_pages(app: &ShellApp, commands: &mut Vec<CommandSpec>) {
    let panels = app.plugins.iter().any(|p| p.plugin.panel_title().is_some());
    let sidebar = app
        .plugins
        .iter()
        .any(|p| p.plugin.sidebar_title().is_some());
    let hide_sidebar = !sidebar || tabs_in_sidebar(app);
    commands.retain(|c| {
        let id = c.id.as_str();
        !(FILE_ONLY.contains(&id)
            || NOT_FOR_PAGES.contains(&id)
            || (id == "shell.toggle_panel" && !panels)
            || (id == "shell.toggle_sidebar" && hide_sidebar))
    });
}

/// Whether the toolbar shows: the user's choice, and in a page app only when a plugin puts a
/// button on it (the shell's own buttons are all for files).
pub(super) fn shows_toolbar(app: &ShellApp) -> bool {
    app.settings.show_toolbar && (!opens_pages(app) || !app.toolbar_items().is_empty())
}

/// Whether View ▸ Toolbar is offered: always, except in a page app with no command that can go
/// on the toolbar.
pub(super) fn offers_toolbar(app: &ShellApp) -> bool {
    !opens_pages(app) || !app.toolbar_candidates().is_empty()
}

/// Whether a plugin's sidebar holds the tabs ([`crate::Plugin::tabs_in_sidebar`]).
pub(super) fn tabs_in_sidebar(app: &ShellApp) -> bool {
    app.sidebar_plugin()
        .is_some_and(|i| app.plugins[i].plugin.tabs_in_sidebar())
}

/// File ▸ Open: ask for files, or for folders in a folder app, and open them.
pub(super) fn open(app: &mut ShellApp, ctx: &egui::Context) {
    let start = app.open_dialog_dir();
    let picked = match folder_words(app) {
        Some(words) => {
            let mut dialog = rfd::FileDialog::new().set_title(words.dialog_title.text());
            if let Some(dir) = start {
                dialog = dialog.set_directory(dir);
            }
            dialog.pick_folders()
        }
        None => {
            let mut dialog = with_filters(rfd::FileDialog::new(), &app.open_filters());
            if let Some(dir) = start {
                dialog = dialog.set_directory(dir);
            }
            dialog.pick_files()
        }
    };
    for path in picked.unwrap_or_default() {
        app.open_path(path, Place::Tab, ctx);
    }
}

/// The first screen's words, for files or for this app's folders.
pub(super) fn first_screen(app: &ShellApp) -> FirstScreen {
    match folder_words(app) {
        Some(words) => FirstScreen {
            heading: words.heading.text().to_string(),
            button: words.open.text().to_string(),
            hint: Some(words.hint.text().to_string()),
            recent: words.recent.text().to_string(),
        },
        None => FirstScreen {
            heading: tr("ここにファイルを落とせます", "Drop a file here").to_string(),
            button: tr("ファイルを開く…", "Open file…").to_string(),
            hint: None,
            recent: tr("最近使ったファイル", "Recent").to_string(),
        },
    }
}

/// The File menu's recent list.
pub(super) fn recent_menu_title(app: &ShellApp) -> &'static str {
    match folder_words(app) {
        Some(words) => words.recent.text(),
        None => tr("最近使ったファイル", "Open recent"),
    }
}

/// What the window says while something is dragged over it.
pub(super) fn drop_text(app: &ShellApp) -> &'static str {
    match folder_words(app) {
        Some(words) => words.drop.text(),
        None => tr("ここに落とすと開きます", "Drop to open"),
    }
}

/// Whether the tab bar has the "+" for a new tab: some kind can make a new
/// document, and the app does not open folders.
pub(super) fn new_tab_button(app: &ShellApp) -> bool {
    folder_words(app).is_none()
        && !tabs_in_sidebar(app)
        && (0..app.providers.len()).any(|i| app.provider_on(i) && app.providers[i].can_create())
}
