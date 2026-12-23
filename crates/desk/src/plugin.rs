//! The plugin contract. Everything the app can do beyond tabs, menus and the
//! palette comes through here, built-in features included: if a feature cannot
//! be written against this module, the fix is to widen this module.
//!
//! A plugin can bring two kinds of thing:
//!
//! * **Document kinds** ([`DocumentProvider`]): what a tab shows. The shell
//!   never looks inside a document, so a text buffer and a read-only view of a
//!   multi-gigabyte log can sit in neighbouring tabs.
//! * **Features** ([`Plugin`]): commands, a side panel, an overlay, status bar
//!   text, and reactions to [`Event`]s.

use std::any::Any;
use std::path::{Path, PathBuf};

use eframe::egui;

use crate::i18n::Words;

/// What a tab shows.
pub trait DocumentView: Any {
    /// Name for the tab, without the unsaved marker.
    fn title(&self) -> String;
    /// The name the document was given when made, such as "Untitled 2",
    /// even while [`Self::title`] shows something taken from its content.
    /// New documents are numbered past these.
    fn given_title(&self) -> String {
        self.title()
    }
    fn path(&self) -> Option<&Path>;
    /// File types the save dialog offers, the first one picked. "All files" follows them.
    fn file_types(&self) -> Vec<FileType> {
        Vec::new()
    }
    /// File name the save dialog starts with. By default the current file's
    /// name; a new document may offer one made from its content.
    fn suggested_file_name(&self) -> Option<String> {
        self.path()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().to_string())
    }
    fn is_dirty(&self) -> bool {
        false
    }
    /// Whether "Save" means anything for this document.
    fn can_save(&self) -> bool {
        false
    }
    /// Write to `path`, or to the current path when `None`.
    fn save(&mut self, _path: Option<&Path>) -> Result<(), String> {
        Err("This document cannot be saved.".to_string())
    }
    /// Read the file again, dropping unsaved changes.
    /// The file was renamed or moved to `to`: show it from there. Returns
    /// false for a kind that cannot, which the shell then opens again.
    fn follow_move(&mut self, _to: &Path) -> bool {
        false
    }
    fn reload(&mut self) -> Result<(), String> {
        Err("This document cannot be reloaded.".to_string())
    }
    /// Draw the document. `take_focus` asks it to take the keyboard.
    fn show(&mut self, ui: &mut egui::Ui, take_focus: bool, actions: &mut Actions);
    /// Called once per frame for the active tab, before plugins run.
    fn status(&mut self, _ui: &mut egui::Ui, _actions: &mut Actions) {}
    /// Called about once a second for every tab.
    fn tick(&mut self, _actions: &mut Actions) {}
    /// Called every frame for every tab, active or not, before anything is
    /// drawn: the place to drain background work so it never stalls behind a
    /// tab nobody is looking at.
    fn poll(&mut self, _ctx: &egui::Context, _actions: &mut Actions) {}
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// A file type a file dialog can show alone, such as "Text files" for `txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileType {
    pub label: String,
    /// Extensions, without the dot.
    pub extensions: Vec<String>,
}

impl FileType {
    pub fn new(label: impl Into<String>, extensions: &[&str]) -> Self {
        Self {
            label: label.into(),
            extensions: extensions.iter().map(|e| (*e).to_string()).collect(),
        }
    }

    /// What the dialog lists, such as "Text files (*.txt)".
    #[must_use]
    pub fn display_name(&self) -> String {
        let patterns: Vec<String> = self.extensions.iter().map(|e| format!("*.{e}")).collect();
        format!("{} ({})", self.label, patterns.join(";"))
    }
}

/// What a kind of document is opened from: a file, a folder (a git
/// repository, a project), or nothing on disk (a page of the app's own). See
/// [`DocumentProvider::opens`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Opens {
    #[default]
    Files,
    /// Each tab is a folder. When every kind of an app says so, the shell
    /// becomes a folder app: File ▸ Open (Ctrl+O) picks folders and is on the
    /// toolbar, the first screen and the recent list speak of folders in these
    /// words, and what only makes sense for files goes away: New and its "+"
    /// beside the tabs, Save, Save as, Save all, and the commands that show
    /// invisible characters.
    Folders(FolderWords),
    /// Each tab is a page the app opens itself (a web page), from nothing on
    /// disk. When every kind of an app says so, the shell becomes a page app:
    /// what only makes sense for files and folders goes away (New, Open, the
    /// recent list, Save, Save as, Save all, Reload from disk, the commands
    /// and settings that show invisible characters, the font settings,
    /// reopening the last tabs, the toolbar, and dropping files on the
    /// window). Theme, language and the plugins' own settings stay.
    Pages,
}

/// How a folder app names what it opens, in both languages. [`Default`]
/// speaks of plain folders; an app with folders of its own kind (git
/// repositories) says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderWords {
    /// File ▸ Open and the first screen's button: "Open folder…".
    pub open: Words,
    /// The folder dialog's title.
    pub dialog_title: Words,
    /// The first screen's heading, while nothing is open.
    pub heading: Words,
    /// The line under the button: that a folder can be dragged in too.
    pub hint: Words,
    /// The recent list, on the first screen and in the File menu.
    pub recent: Words,
    /// Over the window while a folder is dragged onto it.
    pub drop: Words,
}

impl Default for FolderWords {
    fn default() -> Self {
        Self {
            open: Words::new("フォルダを開く…", "Open folder…"),
            dialog_title: Words::new("開くフォルダを選ぶ", "Choose a folder to open"),
            heading: Words::new("フォルダを開いてください", "Open a folder to start"),
            hint: Words::new(
                "フォルダをこの窓へドラッグしても開けます",
                "You can also drag a folder onto this window",
            ),
            recent: Words::new("最近開いたフォルダ", "Recent folders"),
            drop: Words::new("離すとこのフォルダを開きます", "Release to open the folder"),
        }
    }
}

/// Work done off the UI thread. Its result goes back to the same provider's
/// [`DocumentProvider::finish`] on the UI thread.
pub type LoadJob = Box<dyn FnOnce() -> Result<Box<dyn Any + Send>, String> + Send>;

/// Brings a kind of document.
pub trait DocumentProvider {
    /// What this kind is called, for "open this file as…".
    fn kind(&self) -> &'static str;
    /// How much this provider wants the file: the highest non-zero bid opens
    /// it. A text editor bids low on everything, a log viewer bids high on
    /// what it recognizes.
    fn bid(&self, path: &Path) -> u8;
    /// Prepare the slow part of opening. Must not touch the UI.
    fn load(&self, path: &Path) -> LoadJob;
    fn finish(&self, loaded: Box<dyn Any + Send>) -> Box<dyn DocumentView>;
    /// File types the open dialog offers for this kind, after "All files".
    fn file_types(&self) -> Vec<FileType> {
        Vec::new()
    }
    /// What this kind opens: files (the default), or folders, which makes
    /// the app a folder app when every kind says so ([`Opens::Folders`]).
    fn opens(&self) -> Opens {
        Opens::Files
    }
    /// Whether "New" means anything for this kind.
    fn can_create(&self) -> bool {
        false
    }
    /// A new, empty document, if this kind has such a thing.
    fn new_empty(&self, _title: &str) -> Option<Box<dyn DocumentView>> {
        None
    }
    /// A new document holding `text`, if this kind has such a thing.
    fn new_with_text(&self, _title: &str, _text: &str) -> Option<Box<dyn DocumentView>> {
        None
    }
}

/// Something that happened to a document or the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// A tab became active, or the last tab closed.
    ActiveDocumentChanged,
    /// The active document's content changed.
    Edited,
    /// The caret or selection moved in the active document.
    CursorMoved,
    Saved,
    /// Which invisible characters to draw changed. One setting for every kind
    /// of document, owned by the shell. Also sent right after a plugin is
    /// enabled.
    DisplayChanged(Display),
    /// The light/dark look changed. Also sent right after a plugin is enabled.
    ThemeChanged {
        dark: bool,
    },
    /// The language changed ([`crate::i18n::lang`] already says the new one). Commands are
    /// asked for again on their own; this is for text a plugin keeps.
    LanguageChanged,
}

/// What to draw of the characters that are normally invisible.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[expect(clippy::struct_excessive_bools, reason = "legacy")]
pub struct Display {
    /// Spaces and tabs.
    pub whitespace: bool,
    /// Where each line ends, and with what (LF, CRLF).
    pub line_endings: bool,
    /// Control characters such as NUL and ESC, drawn as symbols.
    pub control_chars: bool,
    /// Bytes that are not valid text in the file's encoding.
    pub invalid_bytes: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoticeLevel {
    Info,
    Error,
}

/// What a plugin or document asks the shell to do, applied after the frame.
pub enum Action {
    Notify(NoticeLevel, String),
    Emit(Event),
    ShowPanel(&'static str),
    HidePanel,
    FocusDocument,
    OpenPath(PathBuf),
    /// Open a file in the preview tab, as VS Code's Explorer does on a
    /// single click: the next preview takes that tab over while it has no
    /// changes. Editing it, double-clicking its tab or opening the file any
    /// other way keeps it as an ordinary tab. A file open already is shown
    /// where it is.
    OpenPathPreview(PathBuf),
    /// Open a file in a window of its own. A file open already moves out of
    /// its window into a new one, unless it is alone there.
    OpenPathInNewWindow(PathBuf),
    /// A plugin renamed or moved a file or folder: the tabs showing it, or
    /// files in it, follow ([`DocumentView::follow_move`]).
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
    /// A plugin deleted a file or folder: the tabs showing it, or files in
    /// it, close, unless they have unsaved changes.
    Deleted(PathBuf),
    /// Open a file as a particular [`DocumentProvider::kind`], replacing the
    /// tab that already shows it.
    OpenPathAs {
        path: PathBuf,
        kind: &'static str,
    },
    /// Open a new tab holding this text, using the first provider that can.
    OpenText {
        title: String,
        text: String,
    },
    /// Run a command by id, as if chosen from the palette.
    RunCommand(String),
    /// Add a tab holding this document, without making it active.
    AddDocument(Box<dyn DocumentView>),
    /// Move the tab showing `path`, in the window in front, to just before the tab showing
    /// `before`, or to the end when that is None. The tab in front stays in front; a path
    /// that no tab shows changes nothing. For plugins that list the tabs themselves
    /// ([`Plugin::tabs_in_sidebar`]) and let the user reorder them there.
    MoveTab {
        path: PathBuf,
        before: Option<PathBuf>,
    },
    /// Close every window and end the app, asking about unsaved tabs as
    /// closing the last window does. Cancelling a prompt keeps it running.
    Quit,
    /// Bring the app's window back and to the front: after it was hidden
    /// ([`Plugin::keeps_running_on_close`]), or from behind other windows.
    ShowWindow,
}

/// Options that belong to one window rather than the whole app, such as
/// wrapping long lines. Plugins name them; a window split off from another
/// starts with that window's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowFlags(std::collections::HashMap<String, bool>);

impl WindowFlags {
    /// `None` when this window has not set it: the plugin's default applies.
    pub fn get(&self, key: &str) -> Option<bool> {
        self.0.get(key).copied()
    }

    pub fn set(&mut self, key: impl Into<String>, value: bool) {
        self.0.insert(key.into(), value);
    }
}

/// Menu path of the right-click menu inside a document.
pub const CONTEXT_MENU: &str = "@context";

/// A command the document should offer in its right-click menu.
#[derive(Clone, Debug)]
pub struct ContextItem {
    pub id: String,
    pub title: String,
}

#[derive(Default)]
pub struct Actions {
    queue: Vec<Action>,
    context_items: Vec<ContextItem>,
    window: WindowFlags,
    closing_would_ask: Option<String>,
    asking_to_close: bool,
}

impl Actions {
    pub fn push(&mut self, action: Action) {
        self.queue.push(action);
    }

    /// Take over what was queued on another list.
    pub fn absorb(&mut self, other: Actions) {
        self.queue.extend(other.queue);
    }

    pub fn info(&mut self, message: impl Into<String>) {
        self.push(Action::Notify(NoticeLevel::Info, message.into()));
    }

    pub fn error(&mut self, message: impl Into<String>) {
        self.push(Action::Notify(NoticeLevel::Error, message.into()));
    }

    pub fn emit(&mut self, event: Event) {
        self.push(Action::Emit(event));
    }

    /// What plugins put in the document's right-click menu. A document draws
    /// these and pushes [`Action::RunCommand`] for the one chosen.
    pub fn context_items(&self) -> &[ContextItem] {
        &self.context_items
    }

    /// The options of the window being drawn, or that a command runs in.
    pub fn window(&self) -> &WindowFlags {
        &self.window
    }

    /// Set an option of the window a command runs in (from
    /// [`Plugin::run_command`]). Other windows keep theirs.
    pub fn set_window_flag(&mut self, key: &str, value: bool) {
        self.window.set(key, value);
    }

    /// The shell keeps this current; a plugin's tests may set it too.
    pub fn set_window(&mut self, window: WindowFlags) {
        self.window = window;
    }

    /// Whether ending the app now would stop to ask about unsaved changes:
    /// true when some unsaved tab, in any window, is one no plugin keeps
    /// across closing. Updated before each [`Plugin::on_documents`] pass.
    pub fn closing_would_ask(&self) -> bool {
        self.closing_would_ask.is_some()
    }

    /// The title of the first tab ending the app now would ask about.
    pub fn closing_would_ask_about(&self) -> Option<&str> {
        self.closing_would_ask.as_deref()
    }

    /// The shell keeps this current; a plugin's tests may set it too.
    pub fn set_closing_would_ask(&mut self, tab: Option<String>) {
        self.closing_would_ask = tab;
    }

    /// Whether closing has begun and waits on the user: a window is asking
    /// "Save changes?", or closing a window or the app is stepping through
    /// its unsaved tabs. Until it is answered, nothing may write a document
    /// to its file: "Don't save" has to leave the file as it was. Updated
    /// before each [`Plugin::on_documents`] pass.
    pub fn asking_to_close(&self) -> bool {
        self.asking_to_close
    }

    /// The shell keeps this current; a plugin's tests may set it too.
    pub fn set_asking_to_close(&mut self, asking: bool) {
        self.asking_to_close = asking;
    }

    pub(crate) fn set_context_items(&mut self, items: Vec<ContextItem>) {
        self.context_items = items;
    }

    /// Everything queued so far, for tests of a plugin.
    pub fn drain_actions_for_test(&mut self) -> Vec<Action> {
        self.drain()
    }

    /// The messages queued so far, for tests of a plugin.
    pub fn drain_for_test(&mut self) -> Vec<String> {
        self.drain()
            .into_iter()
            .filter_map(|a| match a {
                Action::Notify(_, message) => Some(message),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn drain(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.queue)
    }
}

/// A key chord. Fires anywhere in the app, so keep these to Ctrl/Alt chords
/// and function keys.
#[derive(Clone, Copy, Debug)]
pub struct Shortcut {
    pub modifiers: egui::Modifiers,
    pub key: egui::Key,
}

impl Shortcut {
    pub const fn new(modifiers: egui::Modifiers, key: egui::Key) -> Self {
        Self { modifiers, key }
    }

    pub const fn ctrl(key: egui::Key) -> Self {
        Self::new(egui::Modifiers::COMMAND, key)
    }

    pub const fn plain(key: egui::Key) -> Self {
        Self::new(egui::Modifiers::NONE, key)
    }
}

/// Something the palette and menus can offer.
#[derive(Clone, Debug)]
pub struct CommandSpec {
    /// Unique across the app. Convention: `plugin.action`.
    pub id: String,
    pub title: String,
    /// Where it appears in the menu bar, `/` separating levels: `"Edit"`,
    /// `"Tools/Format"`. A menu nobody has used yet is created, so a plugin can
    /// add its own. [`CONTEXT_MENU`] puts it in the document's right-click
    /// menu. `None` keeps it palette-only.
    pub menu: Option<&'static str>,
    pub shortcut: Option<Shortcut>,
    /// A shortcut the document handles itself, shown but not bound here.
    pub shortcut_hint: Option<&'static str>,
    /// Its button on the toolbar (see [`nolumia_desk_ui::icons`]). Without one the
    /// button shows the title.
    pub icon: Option<&'static str>,
    /// On the toolbar until the user hides it. Every command with a menu
    /// can be put there from View ▸ Toolbar.
    pub on_toolbar: bool,
    /// Pressed on the toolbar, its icon flies up out of the button for
    /// [`FLY_AWAY`] (a rocket for "Restart to update").
    pub fly_away: bool,
}

/// How long a toolbar icon takes to fly out of its button
/// ([`CommandSpec::fly_away`]); a command that ends the app can wait this long
/// before it does, so the flight is seen.
pub const FLY_AWAY: std::time::Duration = std::time::Duration::from_millis(500);

impl CommandSpec {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            menu: None,
            shortcut: None,
            shortcut_hint: None,
            icon: None,
            on_toolbar: false,
            fly_away: false,
        }
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shown on the toolbar unless the user hides it.
    pub fn on_toolbar(mut self) -> Self {
        self.on_toolbar = true;
        self
    }

    /// Its icon flies up out of the toolbar button when it is pressed there.
    pub fn fly_away(mut self) -> Self {
        self.fly_away = true;
        self
    }

    pub fn menu(mut self, menu: &'static str) -> Self {
        self.menu = Some(menu);
        self
    }

    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn hint(mut self, hint: &'static str) -> Self {
        self.shortcut_hint = Some(hint);
        self
    }
}

/// What a plugin may touch while it runs.
pub struct Cx<'a> {
    pub actions: &'a mut Actions,
    doc: Option<&'a mut Box<dyn DocumentView>>,
}

impl<'a> Cx<'a> {
    /// For hosts, and for testing a plugin without one.
    pub fn new(actions: &'a mut Actions, doc: Option<&'a mut Box<dyn DocumentView>>) -> Self {
        Self { actions, doc }
    }

    /// The active document, if there is one and it is a `T`.
    pub fn document<T: DocumentView>(&mut self) -> Option<&mut T> {
        let doc = self.doc.as_deref_mut()?;
        doc.as_any_mut().downcast_mut::<T>()
    }

    pub fn document_path(&self) -> Option<&Path> {
        self.doc.as_deref().and_then(|d| d.path())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PluginInfo {
    /// Stable: settings are stored under it.
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// On for a new install.
    pub default_enabled: bool,
    /// Off switch hidden: the app is not usable without this plugin.
    pub required: bool,
}

/// A feature. Every method but `info` is optional.
pub trait Plugin {
    fn info(&self) -> PluginInfo;
    fn providers(&mut self) -> Vec<Box<dyn DocumentProvider>> {
        Vec::new()
    }
    fn commands(&self) -> Vec<CommandSpec> {
        Vec::new()
    }
    fn run_command(&mut self, _id: &str, _cx: &mut Cx<'_>) {}
    /// Whether a command shows a check mark in menus, in a window with
    /// these options.
    fn is_checked(&self, _id: &str, _window: &WindowFlags) -> Option<bool> {
        None
    }
    /// Whether a command means anything for the active document. When it does
    /// not, it leaves the menus and the palette, and its key goes on to
    /// whoever does want it: F3 is one plugin's for text and another's for logs.
    fn applies(&self, _id: &str, _cx: &mut Cx<'_>) -> bool {
        true
    }
    /// Whether a command that applies would do anything right now. When it
    /// would not, its menu entry and toolbar button show greyed out and do
    /// not take clicks: Undo with nothing to undo. Asked every frame, so keep
    /// it cheap.
    fn can_run(&self, _id: &str, _cx: &mut Cx<'_>) -> bool {
        true
    }
    fn on_enable(&mut self, _cx: &mut Cx<'_>) {}
    fn on_disable(&mut self, _cx: &mut Cx<'_>) {}
    fn on_event(&mut self, _event: Event, _cx: &mut Cx<'_>) {}
    /// Called about once a second with every open document, active or not,
    /// in every window: the place for work that is about all of them, like
    /// saving.
    fn on_documents(&mut self, _docs: &mut [Box<dyn DocumentView>], _actions: &mut Actions) {}
    /// The app is closing normally, after every unsaved tab was dealt with,
    /// with the tabs of every window. Called once, when the last window
    /// closes, not when one of several does. Not called on a crash, which is
    /// the point for anything that keeps a copy against one.
    fn on_shutdown(&mut self, _docs: &mut [Box<dyn DocumentView>]) {}
    /// The app is ending (its last window closing) and `doc` has unsaved
    /// changes. Return true to keep them yourself in `on_shutdown`, so
    /// closing does not ask about it. A window closing while others stay
    /// open asks about every unsaved tab, as closing each tab does.
    fn keeps_on_exit(&mut self, _doc: &mut dyn DocumentView) -> bool {
        false
    }
    /// Where "Save" writes `doc`, which has no file yet, without showing the
    /// save dialog: a file this plugin already keeps it in. "Save As" still
    /// asks, starting from this file.
    fn save_path(&mut self, _doc: &mut dyn DocumentView) -> Option<PathBuf> {
        None
    }
    /// Called every frame, and while the window is hidden or minimized each
    /// time a repaint is asked for (`ctx.request_repaint`): no window shows
    /// then, so what is drawn is not seen. Keep it cheap.
    fn on_frame(&mut self, _ctx: &egui::Context, _cx: &mut Cx<'_>) {}
    /// Title of this plugin's side panel, if it has one.
    fn panel_title(&self) -> Option<&str> {
        None
    }
    /// Whether the panel applies to the active document. A panel that does
    /// not is left out of the tabs, and closes if it was open.
    fn panel_applies(&self, _cx: &mut Cx<'_>) -> bool {
        true
    }
    fn show_panel(&mut self, _ui: &mut egui::Ui, _cx: &mut Cx<'_>) {}
    /// This plugin's section of the Settings window, if it has options.
    fn show_settings(&mut self, _ui: &mut egui::Ui, _cx: &mut Cx<'_>) {}
    /// Title of this plugin's sidebar: a column on the left beside every
    /// tab, for what belongs to no one document (VS Code's Explorer).
    /// `None` while it has nothing to show. The first plugin with one gets
    /// the column.
    fn sidebar_title(&self) -> Option<String> {
        None
    }
    fn show_sidebar(&mut self, _ui: &mut egui::Ui, _cx: &mut Cx<'_>) {}
    /// Whether this plugin's sidebar is where the tabs are: the shell then
    /// draws no tab bar of its own, and the sidebar is always there (it has
    /// no close button and View has no command to hide it). The plugin
    /// switches tabs with [`Action::OpenPath`] of a tab's path and closes the
    /// one in front with the command `shell.close_tab`.
    fn tabs_in_sidebar(&self) -> bool {
        false
    }
    /// Whether [`Plugin::show_settings`] has anything to show.
    fn has_settings(&self) -> bool {
        false
    }
    /// Short text for the status bar.
    fn status_text(&mut self, _cx: &mut Cx<'_>) -> Option<String> {
        None
    }
    /// Whether to show a spinner before [`Plugin::status_text`]: something
    /// is under way, and the user should see that it took the click.
    fn status_busy(&self) -> bool {
        false
    }
    /// The command a click on [`Plugin::status_text`] runs, if any: the
    /// update plugin's "ready" text restarts into the new version.
    fn status_command(&self) -> Option<String> {
        None
    }
    /// Whether the app keeps running when its last window is closed: the
    /// window hides instead, and the app ends only by [`Action::Quit`]. A tray
    /// icon says yes while it is shown, so the app can still be reached.
    fn keeps_running_on_close(&self) -> bool {
        false
    }
    /// Names of this plugin's own menus (a level of [`CommandSpec::menu`])
    /// in both languages. The shell's menus (File, Edit, View, Tools, Window,
    /// Help) are named already.
    fn menu_titles(&self) -> Vec<crate::i18n::MenuTitle> {
        Vec::new()
    }
    /// Settings to remember between runs.
    fn save_state(&self) -> Option<serde_json::Value> {
        None
    }
    fn load_state(&mut self, _state: &serde_json::Value) {}
}
