//! The whole app without a window, the way eframe runs it, for tests of the
//! shell, of plugins and of apps built on it: frames with keys, the close
//! button, ticks while the window is hidden, later launches, and what the app
//! told its window to do.

use super::*;

/// Window size of the headless frames.
const SCREEN: egui::Vec2 = egui::vec2(1200.0, 800.0);

pub struct Headless {
    pub ctx: egui::Context,
    pub app: ShellApp,
    time: f64,
    launches: Option<std::sync::mpsc::Sender<OpenRequest>>,
}

/// A menu of the menu bar as it shows: its title and the titles of the
/// commands in it (not its submenus), with what the shell adds itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuShown {
    pub title: String,
    pub items: Vec<String>,
}

impl Headless {
    /// The app as it starts, after its first frame.
    pub fn new(config: ShellConfig) -> Headless {
        let ctx = egui::Context::default();
        let mut app = ShellApp::with_context(&ctx, config);
        let (tx, rx) = channel();
        app.accept_requests(rx);
        let mut headless = Headless {
            ctx,
            app,
            time: 0.0,
            launches: Some(tx),
        };
        headless.frame();
        headless
    }

    fn input(&mut self) -> egui::RawInput {
        self.time += 1.0 / 60.0;
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            time: Some(self.time),
            ..egui::RawInput::default()
        }
    }

    /// One frame with the window shown. Returns what the app told the window to do.
    pub fn frame(&mut self) -> Vec<egui::ViewportCommand> {
        let input = self.input();
        self.run(input)
    }

    /// One frame with these events, and these keys held.
    pub fn frame_with(
        &mut self,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> Vec<egui::ViewportCommand> {
        let mut input = self.input();
        // Since egui 0.36 the held keys also arrive as an event.
        input.events = std::iter::once(egui::Event::ModifiersChanged(modifiers))
            .chain(events)
            .collect();
        self.run(input)
    }

    /// Press a key chord, such as Ctrl+Q.
    pub fn press(
        &mut self,
        modifiers: egui::Modifiers,
        key: egui::Key,
    ) -> Vec<egui::ViewportCommand> {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.frame_with(vec![event(true), event(false)], modifiers)
    }

    /// The window's close button.
    pub fn press_close(&mut self) -> Vec<egui::ViewportCommand> {
        let mut input = self.input();
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        self.run(input)
    }

    /// A tick while the window is hidden: eframe runs only the app's logic.
    pub fn hidden_tick(&mut self) -> Vec<egui::ViewportCommand> {
        let input = self.input();
        self.tick(&input)
    }

    /// A tick while the window is minimized: again only the app's logic runs.
    pub fn minimized_tick(&mut self) -> Vec<egui::ViewportCommand> {
        let mut input = self.input();
        let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        window.minimized = Some(true);
        self.tick(&input)
    }

    fn tick(&mut self, input: &egui::RawInput) -> Vec<egui::ViewportCommand> {
        let app = &mut self.app;
        let output = self.ctx.run_logic(input, |ctx| hidden::logic(app, ctx));
        output
            .viewport_commands
            .get(&egui::ViewportId::ROOT)
            .cloned()
            .unwrap_or_default()
    }

    /// Another launch of the app hands it these files (none: a new window).
    pub fn launch_again(&mut self, paths: Vec<PathBuf>) {
        if let Some(tx) = &self.launches {
            let _ = tx.send(OpenRequest { paths });
        }
    }

    /// Whether the window is hidden while the app runs on.
    pub fn is_hidden(&self) -> bool {
        hidden::is_hidden(&self.app)
    }

    /// Whether the app has ended.
    pub fn has_exited(&self) -> bool {
        self.app.exiting
    }

    /// The menu bar as it shows now, in the language in use.
    pub fn menus(&self) -> Vec<MenuShown> {
        let app = &self.app;
        let help = app
            .menu_tree
            .children
            .iter()
            .filter(|m| m.name == HELP_MENU);
        let mut shown: Vec<MenuShown> = app
            .menu_tree
            .children
            .iter()
            .filter(|m| m.name != HELP_MENU && app.node_has_visible(m))
            .chain(help)
            .map(|node| MenuShown {
                title: i18n::menu_title(&node.name, &app.menu_titles),
                items: node
                    .commands
                    .iter()
                    .filter(|&&i| app.command_visible[i])
                    .map(|&i| app.commands[i].title.clone())
                    .collect(),
            })
            .collect();
        if !shown
            .iter()
            .any(|m| m.title == i18n::menu_title(HELP_MENU, &[]))
        {
            shown.push(MenuShown {
                title: i18n::menu_title(HELP_MENU, &[]),
                items: Vec::new(),
            });
        }
        shown
    }

    /// What the first screen (no tab open) says.
    pub fn first_screen(&self) -> folders::FirstScreen {
        folders::first_screen(&self.app)
    }

    /// Whether the tab bar has its "+" for a new tab.
    pub fn has_new_tab_button(&self) -> bool {
        folders::new_tab_button(&self.app)
    }

    /// Whether the shell draws its tab bar (not when a plugin's sidebar holds
    /// the tabs).
    pub fn shows_tab_bar(&self) -> bool {
        !folders::tabs_in_sidebar(&self.app)
    }

    /// Whether the toolbar shows.
    pub fn shows_toolbar(&self) -> bool {
        folders::shows_toolbar(&self.app)
    }

    /// Whether the settings screen has the rows for files (fonts, invisible
    /// characters, reopening the last tabs).
    pub fn has_file_settings(&self) -> bool {
        !folders::opens_pages(&self.app)
    }

    /// The text of the status bar's plugin items, left to right.
    pub fn status_texts(&mut self) -> Vec<String> {
        let mut texts = Vec::new();
        for i in 0..self.app.plugins.len() {
            if self.app.plugins[i].enabled {
                self.app.with_plugin(i, |plugin, cx| {
                    if let Some(text) = plugin.status_text(cx) {
                        texts.push(text);
                    }
                });
            }
        }
        texts
    }

    fn run(&mut self, input: egui::RawInput) -> Vec<egui::ViewportCommand> {
        let app = &mut self.app;
        let output = self.ctx.run_ui(input, |ui| {
            hidden::logic(app, ui.ctx());
            app.frame(ui);
        });
        let commands = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default();
        output.drop_without_applying_deltas();
        commands
    }
}
