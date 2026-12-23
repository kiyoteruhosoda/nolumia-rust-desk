//! The shell without a window, with small plugins standing in for real ones:
//! both languages, hiding to the tray and coming back, a second launch's files
//! landing in new tabs, and quitting.

// Test code is outside the coding rules (the rules check requires this exact list).
#![allow(
    clippy::too_many_lines,
    clippy::excessive_nesting,
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::struct_excessive_bools,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::print_stderr
)]

use std::any::Any;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use egui::{Key, Modifiers, ViewportCommand};
use nolumia_desk::headless::Headless;
use nolumia_desk::i18n::{Lang, LanguageChoice, set_lang};
use nolumia_desk::settings::Settings;
use nolumia_desk::{
    Action, Actions, CommandSpec, Cx, DocumentProvider, DocumentView, FolderWords, LoadJob,
    MenuTitle, Opens, Plugin, PluginInfo, ShellConfig, Words, tr,
};

/// A text file, read whole.
struct Note {
    path: Option<PathBuf>,
    title: String,
}

impl DocumentView for Note {
    fn title(&self) -> String {
        self.title.clone()
    }
    fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    fn show(&mut self, ui: &mut egui::Ui, _take_focus: bool, _actions: &mut Actions) {
        ui.label(&self.title);
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

struct Notes;

impl DocumentProvider for Notes {
    fn kind(&self) -> &'static str {
        "note"
    }
    fn bid(&self, _path: &Path) -> u8 {
        1
    }
    fn load(&self, path: &Path) -> LoadJob {
        let path = path.to_path_buf();
        Box::new(move || {
            std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            Ok(Box::new(path) as Box<dyn Any + Send>)
        })
    }
    fn finish(&self, loaded: Box<dyn Any + Send>) -> Box<dyn DocumentView> {
        let path = *loaded.downcast::<PathBuf>().unwrap();
        let title = path.file_name().unwrap().to_string_lossy().to_string();
        Box::new(Note {
            path: Some(path),
            title,
        })
    }
    fn can_create(&self) -> bool {
        true
    }
    fn new_empty(&self, title: &str) -> Option<Box<dyn DocumentView>> {
        Some(Box::new(Note {
            path: None,
            title: title.to_string(),
        }))
    }
}

/// Brings the notes, a menu of its own, and a status bar text.
struct NotesPlugin;

impl Plugin for NotesPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "notes",
            name: "Notes",
            description: "",
            default_enabled: true,
            required: true,
        }
    }
    fn providers(&mut self) -> Vec<Box<dyn DocumentProvider>> {
        vec![Box::new(Notes)]
    }
    fn commands(&self) -> Vec<CommandSpec> {
        vec![CommandSpec::new("notes.count", tr("数える", "Count")).menu("Notes")]
    }
    fn menu_titles(&self) -> Vec<MenuTitle> {
        vec![MenuTitle {
            key: "Notes",
            ja: "メモ",
            en: "Notes",
        }]
    }
    fn status_text(&mut self, _cx: &mut Cx<'_>) -> Option<String> {
        Some(tr("メモ", "Notes").to_string())
    }
}

/// Stands in for a tray icon: keeps the app running while on, and passes on
/// what its menu was asked for.
struct FakeTray {
    on: Rc<Cell<bool>>,
    asked: Rc<Cell<Option<&'static str>>>,
}

impl Plugin for FakeTray {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "tray",
            name: "Tray",
            description: "",
            default_enabled: true,
            required: true,
        }
    }
    fn keeps_running_on_close(&self) -> bool {
        self.on.get()
    }
    fn on_frame(&mut self, _ctx: &egui::Context, cx: &mut Cx<'_>) {
        match self.asked.take() {
            Some("open") => cx.actions.push(Action::ShowWindow),
            Some("quit") => cx.actions.push(Action::Quit),
            _ => {}
        }
    }
}

struct App {
    shell: Headless,
    dir: tempfile::TempDir,
    tray_on: Rc<Cell<bool>>,
    tray_asks: Rc<Cell<Option<&'static str>>>,
}

fn app_with(settings: Settings) -> App {
    let dir = tempfile::tempdir().unwrap();
    let tray_on = Rc::new(Cell::new(false));
    let tray_asks = Rc::new(Cell::new(None));
    let plugins: Vec<Box<dyn Plugin>> = vec![
        Box::new(NotesPlugin),
        Box::new(FakeTray {
            on: tray_on.clone(),
            asked: tray_asks.clone(),
        }),
    ];
    let shell = Headless::new(ShellConfig {
        app_name: "DeskTest",
        version: "1.2.3",
        plugins,
        open_paths: Vec::new(),
        initial_settings: Some(settings),
        settings_path: Some(dir.path().join("shell.json")),
    });
    App {
        shell,
        dir,
        tray_on,
        tray_asks,
    }
}

fn app(lang: LanguageChoice) -> App {
    app_with(Settings {
        language: lang,
        ..Settings::default()
    })
}

impl App {
    fn file(&self, name: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, name).unwrap();
        path
    }

    /// Frames until the files being opened are open.
    fn settle(&mut self) {
        let until = Instant::now() + Duration::from_secs(5);
        self.shell.frame();
        while self.shell.app.pending_count() > 0 {
            assert!(Instant::now() < until, "files did not open");
            std::thread::sleep(Duration::from_millis(5));
            self.shell.frame();
        }
        self.shell.frame();
    }
}

fn hides(commands: &[ViewportCommand]) -> bool {
    commands.contains(&ViewportCommand::Visible(false))
}

fn shows(commands: &[ViewportCommand]) -> bool {
    commands.contains(&ViewportCommand::Visible(true))
}

#[test]
fn the_menus_and_the_status_bar_speak_the_chosen_language() {
    let mut a = app(LanguageChoice::Ja);
    let menus = a.shell.menus();
    let titles: Vec<&str> = menus.iter().map(|m| m.title.as_str()).collect();
    assert_eq!(titles, ["ファイル", "表示", "メモ", "ヘルプ"]);
    let file = &menus[0].items;
    assert!(file.contains(&"新規".to_string()), "{file:?}");
    assert!(file.contains(&"終了".to_string()), "{file:?}");
    assert_eq!(menus[2].items, ["数える"]);
    assert_eq!(a.shell.status_texts(), ["メモ"]);

    // Switching asks the plugins again: their titles follow.
    a.shell
        .app
        .run_command("shell.lang.en", &a.shell.ctx.clone());
    a.shell.frame();
    let menus = a.shell.menus();
    let titles: Vec<&str> = menus.iter().map(|m| m.title.as_str()).collect();
    assert_eq!(titles, ["File", "View", "Notes", "Help"]);
    assert_eq!(menus[2].items, ["Count"]);
    assert_eq!(a.shell.status_texts(), ["Notes"]);
    // ...and the choice is kept for the next start.
    let kept = Settings::load(&a.dir.path().join("shell.json"));
    assert_eq!(kept.language, LanguageChoice::En);
    set_lang(Lang::En);
}

#[test]
fn closing_without_a_tray_ends_the_app() {
    let mut a = app(LanguageChoice::En);
    a.shell.press_close();
    assert!(a.shell.has_exited());
    assert!(!a.shell.is_hidden());
}

#[test]
fn closing_with_a_tray_hides_and_the_tray_brings_it_back() {
    let mut a = app(LanguageChoice::En);
    a.tray_on.set(true);
    let commands = a.shell.press_close();
    assert!(
        commands.contains(&ViewportCommand::CancelClose),
        "{commands:?}"
    );
    assert!(a.shell.is_hidden());
    assert!(!a.shell.has_exited());
    // eframe runs only the logic while hidden: the window is told to hide there.
    let commands = a.shell.hidden_tick();
    assert!(hides(&commands), "{commands:?}");
    assert!(a.shell.hidden_tick().is_empty(), "told once");

    a.tray_asks.set(Some("open"));
    let commands = a.shell.hidden_tick();
    assert!(shows(&commands), "{commands:?}");
    assert!(commands.contains(&ViewportCommand::Focus), "{commands:?}");
    assert!(!a.shell.is_hidden());
}

#[test]
fn a_second_launch_while_hidden_opens_its_file_in_a_new_tab_and_shows_the_window() {
    let mut a = app(LanguageChoice::En);
    a.tray_on.set(true);
    let first = a.file("first.txt");
    a.shell.launch_again(vec![first]);
    a.settle();
    assert_eq!(a.shell.app.tab_titles(0), ["first.txt"]);

    a.shell.press_close();
    a.shell.hidden_tick();
    let second = a.file("second.txt");
    a.shell.launch_again(vec![second]);
    let commands = a.shell.hidden_tick();
    assert!(shows(&commands), "{commands:?}");
    a.settle();
    assert_eq!(a.shell.app.tab_titles(0), ["first.txt", "second.txt"]);
    assert_eq!(a.shell.app.active_title().as_deref(), Some("second.txt"));
}

#[test]
fn plugins_go_on_while_the_window_is_minimized() {
    let mut a = app(LanguageChoice::En);
    // Nothing is asked for: the window stays as it is.
    assert!(a.shell.minimized_tick().is_empty());

    a.tray_asks.set(Some("open"));
    let commands = a.shell.minimized_tick();
    assert_eq!(
        commands,
        [ViewportCommand::Minimized(false), ViewportCommand::Focus]
    );
    assert!(a.shell.minimized_tick().is_empty(), "told once");

    a.tray_asks.set(Some("quit"));
    let commands = a.shell.minimized_tick();
    assert!(commands.contains(&ViewportCommand::Close), "{commands:?}");
    assert!(a.shell.has_exited());
}

#[test]
fn a_second_launch_while_minimized_opens_its_file_and_restores_the_window() {
    let mut a = app(LanguageChoice::En);
    let file = a.file("first.txt");
    a.shell.launch_again(vec![file]);
    let commands = a.shell.minimized_tick();
    assert!(
        commands.contains(&ViewportCommand::Minimized(false)),
        "{commands:?}"
    );
    a.settle();
    assert_eq!(a.shell.app.tab_titles(0), ["first.txt"]);
}

#[test]
fn quitting_from_the_tray_while_hidden_ends_the_app() {
    let mut a = app(LanguageChoice::En);
    a.tray_on.set(true);
    a.shell.press_close();
    a.shell.hidden_tick();
    a.tray_asks.set(Some("quit"));
    let commands = a.shell.hidden_tick();
    assert!(commands.contains(&ViewportCommand::Close), "{commands:?}");
    assert!(a.shell.has_exited());
}

#[test]
fn ctrl_q_quits_even_with_a_tray() {
    let mut a = app(LanguageChoice::En);
    a.tray_on.set(true);
    a.shell.press(Modifiers::COMMAND, Key::Q);
    a.shell.frame();
    assert!(a.shell.has_exited());
}

/// A kind of document that is a folder, as a git client's repositories are.
struct Folders;

impl DocumentProvider for Folders {
    fn kind(&self) -> &'static str {
        "folder"
    }
    fn bid(&self, path: &Path) -> u8 {
        u8::from(path.is_dir())
    }
    fn load(&self, path: &Path) -> LoadJob {
        let path = path.to_path_buf();
        Box::new(move || Ok(Box::new(path) as Box<dyn Any + Send>))
    }
    fn finish(&self, loaded: Box<dyn Any + Send>) -> Box<dyn DocumentView> {
        let path = *loaded.downcast::<PathBuf>().unwrap();
        let title = path.file_name().unwrap().to_string_lossy().to_string();
        Box::new(Note {
            path: Some(path),
            title,
        })
    }
    fn opens(&self) -> Opens {
        Opens::Folders(FolderWords {
            open: Words::new("リポジトリを開く…", "Open repository…"),
            heading: Words::new("リポジトリを開いてください", "Open a repository to start"),
            ..FolderWords::default()
        })
    }
}

struct FoldersPlugin;

impl Plugin for FoldersPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "folders",
            name: "Folders",
            description: "",
            default_enabled: true,
            required: true,
        }
    }
    fn providers(&mut self) -> Vec<Box<dyn DocumentProvider>> {
        vec![Box::new(Folders)]
    }
}

fn folder_app(lang: LanguageChoice) -> Headless {
    // Kept until the test process ends: the shell writes its settings there.
    let dir = tempfile::tempdir().unwrap().keep();
    Headless::new(ShellConfig {
        app_name: "DeskFolders",
        version: "1.2.3",
        plugins: vec![Box::new(FoldersPlugin)],
        open_paths: Vec::new(),
        initial_settings: Some(Settings {
            language: lang,
            ..Settings::default()
        }),
        settings_path: Some(dir.join("shell.json")),
    })
}

#[test]
fn a_folder_app_opens_folders_in_its_own_words_and_has_no_file_commands() {
    let mut shell = folder_app(LanguageChoice::Ja);
    let file = shell
        .menus()
        .into_iter()
        .find(|m| m.title == "ファイル")
        .unwrap();
    assert!(
        file.items.contains(&"リポジトリを開く…".to_string()),
        "{:?}",
        file.items
    );
    assert!(
        file.items.contains(&"読み直す".to_string()),
        "{:?}",
        file.items
    );
    for gone in ["新規", "開く…", "保存", "名前を付けて保存…", "すべて保存"]
    {
        assert!(
            !file.items.contains(&gone.to_string()),
            "{gone}: {:?}",
            file.items
        );
    }
    let view = shell
        .menus()
        .into_iter()
        .find(|m| m.title == "表示")
        .unwrap();
    for gone in [
        "空白を表示",
        "改行を表示",
        "制御文字を表示",
        "不正なバイトを表示",
    ] {
        assert!(
            !view.items.contains(&gone.to_string()),
            "{gone}: {:?}",
            view.items
        );
    }
    assert!(shell.app.is_on_toolbar("shell.open"), "Open is a button");
    assert!(!shell.has_new_tab_button());
    assert_eq!(shell.app.document_count(), 0, "no blank tab to start with");

    let first = shell.first_screen();
    assert_eq!(first.heading, "リポジトリを開いてください");
    assert_eq!(first.button, "リポジトリを開く…");
    assert_eq!(
        first.hint.as_deref(),
        Some("フォルダをこの窓へドラッグしても開けます")
    );
    assert_eq!(first.recent, "最近開いたフォルダ");

    // Both languages: the app's words follow the switch.
    shell.app.run_command("shell.lang.en", &shell.ctx.clone());
    shell.frame();
    let first = shell.first_screen();
    assert_eq!(first.heading, "Open a repository to start");
    assert_eq!(first.button, "Open repository…");
    let file = shell
        .menus()
        .into_iter()
        .find(|m| m.title == "File")
        .unwrap();
    assert!(
        file.items.contains(&"Open repository…".to_string()),
        "{:?}",
        file.items
    );
    assert!(
        !file.items.contains(&"Save".to_string()),
        "{:?}",
        file.items
    );
    set_lang(Lang::En);
}

#[test]
fn a_folder_app_opens_a_folder_given_to_it() {
    let mut shell = folder_app(LanguageChoice::En);
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir(&folder).unwrap();
    shell.launch_again(vec![folder]);
    let until = Instant::now() + Duration::from_secs(5);
    while shell.app.tab_titles(0) != ["work"] {
        assert!(Instant::now() < until, "the folder did not open");
        std::thread::sleep(Duration::from_millis(5));
        shell.frame();
    }
    assert!(!shell.has_new_tab_button(), "still no + with a tab open");
}

#[test]
fn a_file_app_keeps_its_file_commands_first_screen_and_new_tab_button() {
    let a = app(LanguageChoice::Ja);
    let file = a
        .shell
        .menus()
        .into_iter()
        .find(|m| m.title == "ファイル")
        .unwrap();
    for kept in [
        "新規",
        "開く…",
        "保存",
        "名前を付けて保存…",
        "すべて保存",
        "ディスクから読み直す",
    ] {
        assert!(
            file.items.contains(&kept.to_string()),
            "{kept}: {:?}",
            file.items
        );
    }
    let view = a
        .shell
        .menus()
        .into_iter()
        .find(|m| m.title == "表示")
        .unwrap();
    assert!(
        view.items.contains(&"空白を表示".to_string()),
        "{:?}",
        view.items
    );
    assert!(!a.shell.app.is_on_toolbar("shell.open"));
    assert!(a.shell.has_new_tab_button());
    let first = a.shell.first_screen();
    assert_eq!(first.heading, "ここにファイルを落とせます");
    assert_eq!(first.button, "ファイルを開く…");
    assert_eq!(first.hint, None);
    assert_eq!(first.recent, "最近使ったファイル");
    set_lang(Lang::En);
}

/// A kind of document that is a page of the app's own, at `page:<name>`.
struct Pages;

impl DocumentProvider for Pages {
    fn kind(&self) -> &'static str {
        "page"
    }
    fn bid(&self, path: &Path) -> u8 {
        if path.to_string_lossy().starts_with("page:") {
            200
        } else {
            0
        }
    }
    fn load(&self, path: &Path) -> LoadJob {
        let path = path.to_path_buf();
        Box::new(move || Ok(Box::new(path) as Box<dyn Any + Send>))
    }
    fn finish(&self, loaded: Box<dyn Any + Send>) -> Box<dyn DocumentView> {
        let path = *loaded.downcast::<PathBuf>().unwrap();
        let title = path
            .to_string_lossy()
            .trim_start_matches("page:")
            .to_string();
        Box::new(Note {
            path: Some(path),
            title,
        })
    }
    fn opens(&self) -> Opens {
        Opens::Pages
    }
}

/// Brings the pages; with `in_sidebar`, its sidebar holds the tabs.
struct PagesPlugin {
    in_sidebar: bool,
}

impl Plugin for PagesPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "pages",
            name: "Pages",
            description: "",
            default_enabled: true,
            required: true,
        }
    }
    fn providers(&mut self) -> Vec<Box<dyn DocumentProvider>> {
        vec![Box::new(Pages)]
    }
    fn sidebar_title(&self) -> Option<String> {
        self.in_sidebar.then(String::new)
    }
    fn tabs_in_sidebar(&self) -> bool {
        self.in_sidebar
    }
}

fn page_app(in_sidebar: bool) -> Headless {
    page_app_with(vec![Box::new(PagesPlugin { in_sidebar })])
}

fn page_app_with(plugins: Vec<Box<dyn Plugin>>) -> Headless {
    let dir = tempfile::tempdir().unwrap().keep();
    Headless::new(ShellConfig {
        app_name: "DeskPages",
        version: "1.2.3",
        plugins,
        open_paths: Vec::new(),
        initial_settings: Some(Settings {
            language: LanguageChoice::Ja,
            ..Settings::default()
        }),
        settings_path: Some(dir.join("shell.json")),
    })
}

/// Frames until the pages being opened are open.
fn settle(shell: &mut Headless) {
    let until = Instant::now() + Duration::from_secs(5);
    shell.frame();
    while shell.app.pending_count() > 0 {
        assert!(Instant::now() < until, "pages did not open");
        std::thread::sleep(Duration::from_millis(5));
        shell.frame();
    }
    shell.frame();
}

#[test]
fn a_page_app_has_nothing_for_files_folders_or_text() {
    let mut shell = page_app(false);
    shell.frame();
    let items = |shell: &Headless, title: &str| {
        shell
            .menus()
            .into_iter()
            .find(|m| m.title == title)
            .map(|m| m.items)
            .unwrap_or_default()
    };
    let file = items(&shell, "ファイル");
    for gone in [
        "新規",
        "開く…",
        "保存",
        "名前を付けて保存…",
        "すべて保存",
        "ディスクから読み直す",
    ] {
        assert!(!file.contains(&gone.to_string()), "{gone}: {file:?}");
    }
    assert!(file.contains(&"タブを閉じる".to_string()), "{file:?}");
    let view = items(&shell, "表示");
    for gone in [
        "空白を表示",
        "改行を表示",
        "制御文字を表示",
        "不正なバイトを表示",
        "サイドパネルの表示・非表示",
        "サイドバーの表示・非表示",
    ] {
        assert!(!view.contains(&gone.to_string()), "{gone}: {view:?}");
    }
    assert!(view.contains(&"設定…".to_string()), "{view:?}");
    assert!(!shell.shows_toolbar());
    assert!(!shell.has_file_settings());
    assert!(!shell.has_new_tab_button());
    // Without a sidebar for the tabs, the shell's tab bar holds them.
    assert!(shell.shows_tab_bar());
    // F5 and Ctrl+O are free for the app.
    assert!(!shell.app.is_command_available("shell.reload"));
    assert!(!shell.app.is_command_available("shell.open"));
}

/// Puts one command of a page app on the toolbar.
struct PageButton;

impl Plugin for PageButton {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "page-button",
            name: "Page button",
            description: "",
            default_enabled: true,
            required: true,
        }
    }
    fn commands(&self) -> Vec<CommandSpec> {
        vec![
            CommandSpec::new("pages.list", "List")
                .icon(nolumia_desk_ui::icons::LIST_BULLETS)
                .menu("View")
                .on_toolbar(),
        ]
    }
}

#[test]
fn a_page_app_shows_the_toolbar_when_a_plugin_puts_a_button_on_it() {
    let mut shell = page_app_with(vec![
        Box::new(PagesPlugin { in_sidebar: false }),
        Box::new(PageButton),
    ]);
    shell.frame();
    assert!(shell.shows_toolbar());
    // Only the plugin's button: the shell's own buttons are for files.
    assert_eq!(
        shell.app.toolbar_buttons(),
        [("pages.list".to_string(), true)]
    );
    // The user can still hide it.
    shell.app.set_on_toolbar("pages.list", false);
    shell.frame();
    assert!(!shell.shows_toolbar());
}

#[test]
fn a_file_app_keeps_its_file_settings_and_tab_bar() {
    let mut a = app(LanguageChoice::Ja);
    a.shell.frame();
    assert!(a.shell.has_file_settings());
    assert!(a.shell.shows_tab_bar());
    assert!(a.shell.shows_toolbar());
}

#[test]
fn tabs_in_a_sidebar_replace_the_tab_bar_and_the_sidebar_stays() {
    let mut shell = page_app(true);
    settle(&mut shell);
    assert!(!shell.shows_tab_bar());
    assert!(shell.app.sidebar_shown());
    let view = shell
        .menus()
        .into_iter()
        .find(|m| m.title == "表示")
        .map(|m| m.items)
        .unwrap_or_default();
    assert!(
        !view.contains(&"サイドバーの表示・非表示".to_string()),
        "{view:?}"
    );
    // Ctrl+Shift+E does not hide it.
    shell.press(Modifiers::COMMAND | Modifiers::SHIFT, Key::E);
    shell.frame();
    assert!(shell.app.sidebar_shown());

    // The plugin switches tabs by path and closes the one in front. One at a time: pages
    // load in the background, and those opened together become tabs in the order they finish.
    for name in ["page:a", "page:b", "page:c"] {
        shell.app.request(Action::OpenPath(PathBuf::from(name)));
        settle(&mut shell);
    }
    assert_eq!(shell.app.tab_titles(0), ["a", "b", "c"]);
    shell.app.request(Action::OpenPath(PathBuf::from("page:a")));
    settle(&mut shell);
    assert_eq!(shell.app.active_title().as_deref(), Some("a"));
    shell.app.request(Action::OpenPath(PathBuf::from("page:b")));
    shell
        .app
        .request(Action::RunCommand("shell.close_tab".into()));
    settle(&mut shell);
    assert_eq!(shell.app.tab_titles(0), ["a", "c"]);
}

#[test]
fn a_plugin_moves_tabs_and_the_tab_in_front_stays_in_front() {
    let mut shell = page_app(true);
    // One at a time, so the tabs are in this order (see above).
    for name in ["page:a", "page:b", "page:c", "page:d"] {
        shell.app.request(Action::OpenPath(PathBuf::from(name)));
        settle(&mut shell);
    }
    shell.app.request(Action::OpenPath(PathBuf::from("page:b")));
    settle(&mut shell);
    let move_tab = |shell: &mut Headless, path: &str, before: Option<&str>| {
        shell.app.request(Action::MoveTab {
            path: PathBuf::from(path),
            before: before.map(PathBuf::from),
        });
        settle(shell);
    };
    move_tab(&mut shell, "page:d", Some("page:a"));
    assert_eq!(shell.app.tab_titles(0), ["d", "a", "b", "c"]);
    assert_eq!(shell.app.active_title().as_deref(), Some("b"));
    move_tab(&mut shell, "page:b", None);
    assert_eq!(shell.app.tab_titles(0), ["d", "a", "c", "b"]);
    assert_eq!(shell.app.active_title().as_deref(), Some("b"));
    move_tab(&mut shell, "page:a", Some("page:b"));
    assert_eq!(shell.app.tab_titles(0), ["d", "c", "a", "b"]);
    assert_eq!(shell.app.active_title().as_deref(), Some("b"));
    // Ctrl+Tab follows the new order.
    shell
        .app
        .request(Action::RunCommand("shell.next_tab".into()));
    settle(&mut shell);
    assert_eq!(shell.app.active_title().as_deref(), Some("d"));
    // Paths no tab shows change nothing.
    move_tab(&mut shell, "page:x", None);
    move_tab(&mut shell, "page:a", Some("page:x"));
    assert_eq!(shell.app.tab_titles(0), ["d", "c", "a", "b"]);
}
