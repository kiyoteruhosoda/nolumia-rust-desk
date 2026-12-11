//! The tray icon: its menu opens the window or quits, a double click opens the window, and closing
//! the window can leave the app running in the tray (a setting, on by default).
//!
//! The icon itself is a [`TrayHost`]: [`SystemTray`] on Windows, a fake in tests. Without an icon
//! (other systems, or when Windows refuses one) closing the window always quits, so the app is
//! never left running with no way back.

// Test code is outside the coding rules (tools/rules/check.py requires this exact list).
#![cfg_attr(
    test,
    allow(
        clippy::too_many_lines,
        clippy::excessive_nesting,
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        clippy::struct_excessive_bools,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::print_stdout,
        clippy::print_stderr
    )
)]

mod system;

use std::sync::Arc;

use nolumia_desk::i18n::{Lang, lang};
use nolumia_desk::{Action, CommandSpec, Cx, Event, Plugin, PluginInfo, WindowFlags, tr};

pub use system::SystemTray;

pub const CLOSE_TO_TRAY: &str = "tray.close_to_tray";

/// What the user did with the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// "Open" in the menu, or a double click on the icon.
    Open,
    Quit,
}

/// The texts of the icon, in the app's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayLabels {
    pub open: String,
    pub quit: String,
    pub tooltip: String,
}

impl TrayLabels {
    pub fn new(app_name: &str, lang: Lang) -> TrayLabels {
        TrayLabels {
            open: match lang {
                Lang::Ja => format!("{app_name} を開く"),
                Lang::En => format!("Open {app_name}"),
            },
            quit: lang.pick("終了", "Quit").into(),
            tooltip: app_name.into(),
        }
    }
}

/// Wakes the app (asks for a frame) from the icon's handlers.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Where the icon lives.
pub trait TrayHost {
    /// Puts the icon in the tray. False when there is none (then closing quits).
    fn show(&mut self, labels: &TrayLabels, wake: Wake) -> bool;
    /// The language changed.
    fn relabel(&mut self, labels: &TrayLabels);
    /// What the user did since the last call.
    fn take_events(&mut self) -> Vec<TrayEvent>;
}

pub struct TrayPlugin {
    app_name: &'static str,
    host: Box<dyn TrayHost>,
    /// The setting: closing the window leaves the app in the tray.
    close_to_tray: bool,
    /// Whether the icon was put in the tray yet (on the first frame, when the app can be woken).
    started: bool,
    /// The icon is in the tray.
    shown: bool,
}

impl TrayPlugin {
    pub fn new(app_name: &'static str, host: Box<dyn TrayHost>) -> TrayPlugin {
        TrayPlugin {
            app_name,
            host,
            close_to_tray: true,
            started: false,
            shown: false,
        }
    }

    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray
    }

    /// The icon is in the tray.
    pub fn is_shown(&self) -> bool {
        self.shown
    }
}

impl Plugin for TrayPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "tray",
            name: tr("トレイ", "Tray"),
            description: tr(
                "通知領域のアイコン。閉じてもトレイに残せます。",
                "The icon in the notification area; the app can keep running there when closed.",
            ),
            default_enabled: true,
            required: true,
        }
    }

    fn commands(&self) -> Vec<CommandSpec> {
        vec![
            CommandSpec::new(
                CLOSE_TO_TRAY,
                tr(
                    "閉じてもトレイに残す",
                    "Keep running in the tray when closed",
                ),
            )
            .menu("View"),
        ]
    }

    fn can_run(&self, id: &str, _cx: &mut Cx<'_>) -> bool {
        id == CLOSE_TO_TRAY && self.shown
    }

    fn is_checked(&self, id: &str, _window: &WindowFlags) -> Option<bool> {
        (id == CLOSE_TO_TRAY).then_some(self.close_to_tray)
    }

    fn run_command(&mut self, id: &str, _cx: &mut Cx<'_>) {
        if id == CLOSE_TO_TRAY {
            self.close_to_tray = !self.close_to_tray;
        }
    }

    fn on_frame(&mut self, ctx: &egui::Context, cx: &mut Cx<'_>) {
        if !self.started {
            self.started = true;
            let ctx = ctx.clone();
            let wake: Wake = Arc::new(move || ctx.request_repaint());
            self.shown = self
                .host
                .show(&TrayLabels::new(self.app_name, lang()), wake);
        }
        for event in self.host.take_events() {
            cx.actions.push(match event {
                TrayEvent::Open => Action::ShowWindow,
                TrayEvent::Quit => Action::Quit,
            });
        }
    }

    fn on_event(&mut self, event: Event, _cx: &mut Cx<'_>) {
        if event == Event::LanguageChanged && self.shown {
            self.host.relabel(&TrayLabels::new(self.app_name, lang()));
        }
    }

    fn keeps_running_on_close(&self) -> bool {
        self.shown && self.close_to_tray
    }

    fn has_settings(&self) -> bool {
        true
    }

    fn show_settings(&mut self, ui: &mut egui::Ui, _cx: &mut Cx<'_>) {
        let label = tr(
            "ウィンドウを閉じてもトレイに残す（終了はトレイのメニューか ファイル ▸ 終了）",
            "Keep running in the tray when the window is closed (quit from the tray menu or File ▸ Quit)",
        );
        ui.add_enabled(
            self.shown,
            egui::Checkbox::new(&mut self.close_to_tray, label),
        );
        if !self.shown {
            ui.weak(tr(
                "この環境ではトレイアイコンが使えないため、閉じると終了します。",
                "There is no tray icon here, so closing the window quits.",
            ));
        }
    }

    fn save_state(&self) -> Option<serde_json::Value> {
        Some(serde_json::json!({ "close_to_tray": self.close_to_tray }))
    }

    fn load_state(&mut self, state: &serde_json::Value) {
        if let Some(on) = state
            .get("close_to_tray")
            .and_then(serde_json::Value::as_bool)
        {
            self.close_to_tray = on;
        }
    }
}
