//! Commands: dispatch, shortcuts and the actions plugins ask for.

use super::*;

impl ShellApp {
    // ---- commands -------------------------------------------------------

    /// Run a command by id, as if chosen from the palette.
    pub fn run_command(&mut self, id: &str, ctx: &egui::Context) {
        // Whatever a command changed shows now, not on the next mouse move:
        // a menu click's frame has already drawn the document.
        ctx.request_repaint();
        // The command sees the options of the window it ran in, and what it
        // sets there stays there.
        let window = self.win.id;
        self.actions.set_window(self.win.flags.clone());
        self.dispatch_command(id, ctx);
        if self.win.id == window {
            self.win.flags = self.actions.window().clone();
        }
    }

    pub(super) fn dispatch_command(&mut self, id: &str, ctx: &egui::Context) {
        match id {
            "shell.new" => self.new_document(),
            "shell.open" => folders::open(self, ctx),
            "shell.save" => {
                if let Some(a) = self.win.active {
                    self.save_tab(a, false);
                }
            }
            "shell.save_as" => {
                if let Some(a) = self.win.active {
                    self.save_tab(a, true);
                }
            }
            "shell.save_all" => save_all(self),
            "shell.reload" => {
                if let Some(a) = self.win.active {
                    self.reload_tab(a);
                }
            }
            "shell.close_tab" => {
                if let Some(a) = self.win.active {
                    self.request_close_tab(a);
                }
            }
            "shell.next_tab" => self.step_tab(1),
            "shell.prev_tab" => self.step_tab(-1),
            "shell.palette" => {
                self.win.palette_open = !self.win.palette_open;
                self.win.palette_cursor = 0;
            }
            "shell.settings" => self.win.settings_open = true,
            "shell.toggle_panel" => self.toggle_panel(),
            "shell.toggle_sidebar" => self.win.sidebar_hidden = !self.win.sidebar_hidden,
            "shell.about" => self.win.about_open = true,
            "shell.show_whitespace" => {
                self.settings.shown.show_whitespace = !self.settings.shown.show_whitespace;
            }
            "shell.show_line_endings" => {
                self.settings.shown.show_line_endings = !self.settings.shown.show_line_endings;
            }
            "shell.show_control_chars" => {
                self.settings.shown.show_control_chars = !self.settings.shown.show_control_chars;
            }
            "shell.show_invalid_bytes" => {
                self.settings.shown.show_invalid_bytes = !self.settings.shown.show_invalid_bytes;
            }
            "shell.theme.system" => self.settings.theme = ThemeChoice::System,
            "shell.theme.dark" => self.settings.theme = ThemeChoice::Dark,
            "shell.theme.light" => self.settings.theme = ThemeChoice::Light,
            "shell.lang.auto" => self.settings.language = i18n::LanguageChoice::Auto,
            "shell.lang.ja" => self.settings.language = i18n::LanguageChoice::Ja,
            "shell.lang.en" => self.settings.language = i18n::LanguageChoice::En,
            "shell.quit" => self.start_quit(),
            _ => {
                let owner = self
                    .commands
                    .iter()
                    .position(|c| c.id == id)
                    .and_then(|at| self.command_owner[at]);
                if let Some(index) = owner {
                    self.with_plugin(index, |plugin, cx| plugin.run_command(id, cx));
                }
            }
        }
    }

    pub(super) fn reload_tab(&mut self, index: usize) {
        if let Some(doc) = self.win.docs.get_mut(index) {
            match doc.reload() {
                Ok(()) => self.actions.emit(Event::Edited),
                Err(e) => self.actions.error(e),
            }
        }
    }

    pub(super) fn step_tab(&mut self, delta: i32) {
        let len = self.win.docs.len() as i32;
        if len == 0 {
            return;
        }
        let current = self.win.active.unwrap_or(0) as i32;
        self.set_active(Some((current + delta).rem_euclid(len) as usize));
    }

    /// The panels on offer for the active document, in plugin order.
    pub(super) fn panel_ids(&mut self) -> Vec<&'static str> {
        let mut ids = Vec::new();
        for loaded in &self.plugins {
            if !loaded.enabled || loaded.plugin.panel_title().is_none() {
                continue;
            }
            let doc = self.win.active.and_then(|a| self.win.docs.get_mut(a));
            let mut cx = Cx::new(&mut self.actions, doc);
            if loaded.plugin.panel_applies(&mut cx) {
                ids.push(loaded.plugin.info().id);
            }
        }
        ids
    }

    pub(super) fn toggle_panel(&mut self) {
        self.win.panel = match self.win.panel {
            Some(_) => None,
            None => self.panel_ids().first().copied(),
        };
    }

    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.win.close_prompt.is_some() {
            return;
        }
        // More modifiers first, so Ctrl+Shift+S is not taken by Ctrl+S.
        let mut chords: Vec<(Shortcut, usize)> = self
            .commands
            .iter()
            .enumerate()
            .filter(|(at, _)| self.command_visible[*at])
            .filter_map(|(at, c)| c.shortcut.map(|s| (s, at)))
            .collect();
        chords.sort_by_key(|(s, _)| {
            std::cmp::Reverse(
                u8::from(s.modifiers.shift)
                    + u8::from(s.modifiers.alt)
                    + u8::from(s.modifiers.command),
            )
        });
        let mut fired = None;
        ctx.input_mut(|i| {
            for (chord, at) in &chords {
                if i.consume_key(chord.modifiers, chord.key) {
                    fired = Some(*at);
                    break;
                }
            }
        });
        if let Some(at) = fired {
            let id = self.commands[at].id.clone();
            // The palette owns the keyboard, except for the chord that closes it.
            if !self.win.palette_open || id == "shell.palette" {
                self.run_command(&id, ctx);
            }
        }
    }

    pub(super) fn apply_actions(&mut self, ctx: &egui::Context) {
        // Handling an action can queue more; a bound keeps a plugin loop from
        // hanging the frame.
        for _ in 0..8 {
            let actions = self.actions.drain();
            if actions.is_empty() {
                return;
            }
            for action in actions {
                match action {
                    Action::Notify(level, message) => {
                        self.win.notice = Some(Notice {
                            level,
                            message,
                            at: Instant::now(),
                        });
                    }
                    Action::Emit(event) => self.emit(event),
                    Action::ShowPanel(id) => self.win.panel = Some(id),
                    Action::HidePanel => {
                        self.win.panel = None;
                        self.win.focus_document = true;
                    }
                    Action::FocusDocument => self.win.focus_document = true,
                    Action::OpenPath(path) => self.open_path(path, Place::Tab, ctx),
                    Action::OpenPathPreview(path) => self.open_path(path, Place::Preview, ctx),
                    Action::OpenPathInNewWindow(path) => {
                        self.open_path(path, Place::NewWindow, ctx);
                    }
                    Action::Renamed { from, to } => {
                        self.file_changes.push(FileChange::Renamed { from, to });
                    }
                    Action::Deleted(path) => self.file_changes.push(FileChange::Deleted(path)),
                    Action::OpenPathAs { path, kind } => self.open_path_as(path, kind, ctx),
                    Action::OpenText { title, text } => {
                        let doc = (0..self.providers.len())
                            .filter(|&i| self.provider_on(i))
                            .find_map(|i| self.providers[i].new_with_text(&title, &text));
                        if let Some(doc) = doc {
                            self.win.docs.push(doc);
                            self.set_active(Some(self.win.docs.len() - 1));
                        }
                    }
                    Action::RunCommand(id) => self.run_command(&id, ctx),
                    Action::Quit => self.start_quit(),
                    Action::ShowWindow => hidden::show(self),
                    Action::MoveTab { path, before } => move_tab(self, &path, before.as_deref()),
                    Action::AddDocument(doc) => {
                        // A blank first page gives way, as it does for a file.
                        let blank = self.win.is_blank();
                        if blank {
                            self.win.docs.clear();
                        }
                        self.win.docs.push(doc);
                        if self.win.active.is_none() || blank {
                            self.set_active(Some(self.win.docs.len() - 1));
                        }
                    }
                }
            }
        }
    }
}

/// [`Action::MoveTab`]: the tabs are found by the path they show.
fn move_tab(app: &mut ShellApp, path: &Path, before: Option<&Path>) {
    let index_of = |docs: &[Box<dyn DocumentView>], path: &Path| {
        docs.iter().position(|doc| doc.path() == Some(path))
    };
    let Some(from) = index_of(&app.win.docs, path) else {
        return;
    };
    let to = match before {
        Some(before) => match index_of(&app.win.docs, before) {
            Some(at) => at,
            None => return,
        },
        None => app.win.docs.len(),
    };
    app.reorder_tab(from, to);
}

/// Save every changed tab of the window, in tab order. A tab with no file
/// yet asks where, as Save does; cancelling skips only that tab.
fn save_all(app: &mut ShellApp) {
    let saved = (0..app.win.docs.len())
        .filter(|&i| {
            let doc = &app.win.docs[i];
            doc.can_save() && doc.is_dirty() && app.save_tab(i, false)
        })
        .count();
    if saved > 0 {
        let files = if saved == 1 { "file" } else { "files" };
        app.actions.info(trf(
            format!("{saved} 個のファイルを保存しました"),
            format!("Saved {saved} {files}"),
        ));
    }
}
