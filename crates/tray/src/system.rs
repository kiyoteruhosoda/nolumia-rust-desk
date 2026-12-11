//! The real tray icon: Windows' notification area (tray-icon). Elsewhere there is none, and the
//! app quits when its window is closed.
//!
//! tray-icon calls its handlers on the main thread while eframe's event loop runs; they only
//! queue the event and wake the app, whose `logic` runs even while the window is hidden.

use std::sync::{Arc, Mutex};

use crate::{TrayEvent, TrayHost, TrayLabels, Wake};

type Queue = Arc<Mutex<Vec<TrayEvent>>>;

/// The notification-area icon. `rgba` is the icon's pixels, `size` its width and height.
pub struct SystemTray {
    rgba: Vec<u8>,
    size: u32,
    queue: Queue,
    #[cfg(windows)]
    shown: Option<imp::Shown>,
}

impl SystemTray {
    pub fn new(rgba: Vec<u8>, size: u32) -> SystemTray {
        SystemTray {
            rgba,
            size,
            queue: Queue::default(),
            #[cfg(windows)]
            shown: None,
        }
    }
}

impl TrayHost for SystemTray {
    fn show(&mut self, labels: &TrayLabels, wake: Wake) -> bool {
        imp::show(self, labels, wake)
    }

    fn relabel(&mut self, labels: &TrayLabels) {
        imp::relabel(self, labels);
    }

    fn take_events(&mut self) -> Vec<TrayEvent> {
        self.queue
            .lock()
            .map(|mut events| std::mem::take(&mut *events))
            .unwrap_or_default()
    }
}

#[cfg(windows)]
mod imp {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use super::*;

    fn push(queue: &Queue, event: TrayEvent) {
        if let Ok(mut events) = queue.lock() {
            events.push(event);
        }
    }

    pub struct Shown {
        /// Removes the icon when dropped.
        icon: TrayIcon,
        open: MenuItem,
        quit: MenuItem,
    }

    pub fn show(tray: &mut SystemTray, labels: &TrayLabels, wake: Wake) -> bool {
        let open = MenuItem::new(&labels.open, true, None);
        let quit = MenuItem::new(&labels.quit, true, None);
        let menu = Menu::new();
        if menu
            .append_items(&[&open, &PredefinedMenuItem::separator(), &quit])
            .is_err()
        {
            return false;
        }
        let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
        let queue = tray.queue.clone();
        let menu_wake = wake.clone();
        // muda takes the handler as an `Arc<dyn Fn>`.
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            if e.id == open_id {
                push(&queue, TrayEvent::Open);
            } else if e.id == quit_id {
                push(&queue, TrayEvent::Quit);
            }
            menu_wake();
        })));
        // A double click opens the window; the menu is on the right button.
        let queue = tray.queue.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = e
            {
                push(&queue, TrayEvent::Open);
                wake();
            }
        }));
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(&labels.tooltip);
        if let Ok(icon) = Icon::from_rgba(tray.rgba.clone(), tray.size, tray.size) {
            builder = builder.with_icon(icon);
        }
        match builder.build() {
            Ok(icon) => {
                tray.shown = Some(Shown { icon, open, quit });
                true
            }
            Err(_) => false,
        }
    }

    pub fn relabel(tray: &mut SystemTray, labels: &TrayLabels) {
        if let Some(shown) = &tray.shown {
            shown.open.set_text(&labels.open);
            shown.quit.set_text(&labels.quit);
            let _ = shown.icon.set_tooltip(Some(&labels.tooltip));
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn show(tray: &mut SystemTray, _labels: &TrayLabels, _wake: Wake) -> bool {
        // Keep the fields read on every platform.
        let _ = (tray.rgba.len(), tray.size);
        false
    }

    pub fn relabel(_tray: &mut SystemTray, _labels: &TrayLabels) {}
}
