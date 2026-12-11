//! The tray inside the frame, with a fake icon: closing hides, the icon's menu brings the window
//! back or quits while it is hidden, the setting, the language, and no icon means closing quits.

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

use std::cell::RefCell;
use std::rc::Rc;

use egui::ViewportCommand;
use nolumia_desk::ShellConfig;
use nolumia_desk::headless::Headless;
use nolumia_desk::i18n::LanguageChoice;
use nolumia_desk::settings::Settings;
use nolumia_tray::{CLOSE_TO_TRAY, TrayEvent, TrayHost, TrayLabels, TrayPlugin, Wake};

#[derive(Default)]
struct FakeState {
    labels: Vec<TrayLabels>,
    events: Vec<TrayEvent>,
    wake: Option<Wake>,
}

struct FakeTray {
    state: Rc<RefCell<FakeState>>,
    available: bool,
}

impl TrayHost for FakeTray {
    fn show(&mut self, labels: &TrayLabels, wake: Wake) -> bool {
        let mut state = self.state.borrow_mut();
        state.labels.push(labels.clone());
        state.wake = Some(wake);
        self.available
    }
    fn relabel(&mut self, labels: &TrayLabels) {
        self.state.borrow_mut().labels.push(labels.clone());
    }
    fn take_events(&mut self) -> Vec<TrayEvent> {
        std::mem::take(&mut self.state.borrow_mut().events)
    }
}

struct App {
    shell: Headless,
    state: Rc<RefCell<FakeState>>,
    dir: tempfile::TempDir,
}

fn app_in(dir: tempfile::TempDir, available: bool, language: LanguageChoice) -> App {
    let state = Rc::new(RefCell::new(FakeState::default()));
    let settings_path = dir.path().join("shell.json");
    let initial = (!settings_path.exists()).then(|| Settings {
        language,
        ..Settings::default()
    });
    let shell = Headless::new(ShellConfig {
        app_name: "Sample",
        version: "0.1.0",
        plugins: vec![Box::new(TrayPlugin::new(
            "Sample",
            Box::new(FakeTray {
                state: state.clone(),
                available,
            }),
        ))],
        open_paths: Vec::new(),
        initial_settings: initial,
        settings_path: Some(settings_path),
    });
    App { shell, state, dir }
}

fn app(available: bool) -> App {
    app_in(tempfile::tempdir().unwrap(), available, LanguageChoice::En)
}

impl App {
    fn click(&mut self, event: TrayEvent) {
        self.state.borrow_mut().events.push(event);
        let wake = self.state.borrow().wake.clone().unwrap();
        wake();
    }
}

#[test]
fn the_icon_is_shown_at_start_with_its_menu_in_the_app_language() {
    let a = app_in(tempfile::tempdir().unwrap(), true, LanguageChoice::Ja);
    let labels = a.state.borrow().labels.clone();
    assert_eq!(labels.len(), 1);
    assert_eq!(labels[0].open, "Sample を開く");
    assert_eq!(labels[0].quit, "終了");
    let view = a
        .shell
        .menus()
        .into_iter()
        .find(|m| m.title == "表示")
        .unwrap();
    assert!(
        view.items.contains(&"閉じてもトレイに残す".to_string()),
        "{view:?}"
    );
}

#[test]
fn switching_the_language_relabels_the_icon() {
    let mut a = app(true);
    a.shell
        .app
        .run_command("shell.lang.ja", &a.shell.ctx.clone());
    a.shell.frame();
    let last = a.state.borrow().labels.last().cloned().unwrap();
    assert_eq!(last.open, "Sample を開く");
}

#[test]
fn closing_hides_to_the_tray_and_the_menu_brings_it_back() {
    let mut a = app(true);
    a.shell.press_close();
    assert!(a.shell.is_hidden());
    assert!(!a.shell.has_exited());
    assert!(
        a.shell
            .hidden_tick()
            .contains(&ViewportCommand::Visible(false))
    );

    a.click(TrayEvent::Open);
    let commands = a.shell.hidden_tick();
    assert!(
        commands.contains(&ViewportCommand::Visible(true)),
        "{commands:?}"
    );
    assert!(!a.shell.is_hidden());
}

#[test]
fn quit_in_the_tray_menu_ends_the_app_while_hidden() {
    let mut a = app(true);
    a.shell.press_close();
    a.shell.hidden_tick();
    a.click(TrayEvent::Quit);
    let commands = a.shell.hidden_tick();
    assert!(commands.contains(&ViewportCommand::Close), "{commands:?}");
    assert!(a.shell.has_exited());
}

#[test]
fn with_the_setting_off_closing_quits_and_the_choice_is_kept() {
    let mut a = app(true);
    a.shell.app.run_command(CLOSE_TO_TRAY, &a.shell.ctx.clone());
    a.shell.press_close();
    assert!(a.shell.has_exited());
    // The next start remembers it.
    let dir = a.dir;
    let b = app_in(dir, true, LanguageChoice::En);
    let view = b
        .shell
        .menus()
        .into_iter()
        .find(|m| m.title == "View")
        .unwrap();
    assert!(
        view.items
            .contains(&"Keep running in the tray when closed".to_string())
    );
    let kept = Settings::load(&b.dir.path().join("shell.json"));
    assert_eq!(
        kept.plugin_state["tray"]["close_to_tray"],
        serde_json::json!(false)
    );
}

#[test]
fn without_an_icon_closing_quits() {
    let mut a = app(false);
    a.shell.press_close();
    assert!(a.shell.has_exited());
    assert!(!a.shell.is_hidden());
}
