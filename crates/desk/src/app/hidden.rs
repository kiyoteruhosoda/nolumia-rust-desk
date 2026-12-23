//! Running on with the window hidden: when a plugin keeps the app running
//! after its last window closes ([`Plugin::keeps_running_on_close`], a tray
//! icon), closing hides the window, and only [`Action::Quit`] ends the app.
//!
//! While hidden, eframe calls only [`eframe::App::logic`], so everything the
//! app must still do without a window happens here: later launches' files
//! (they bring the window back), plugins' frames, and what they ask for.
//! The same goes for a minimized window: eframe draws no frame of it either.

use super::*;

/// Every frame, shown or hidden. Only does work while no window can be seen:
/// a shown window does it all in [`ShellApp::frame`].
pub(super) fn logic(app: &mut ShellApp, ctx: &egui::Context) {
    let minimized = all_minimized(ctx);
    if (app.visibility.hidden || minimized) && !app.exiting {
        let asked = app.is_prompting();
        // A later launch brings the window back, with its files.
        if app.take_requests(ctx) {
            show(app);
        }
        for i in 0..app.plugins.len() {
            if app.plugins[i].enabled {
                app.with_plugin(i, |plugin, cx| plugin.on_frame(ctx, cx));
            }
        }
        app.apply_actions(ctx);
        app.continue_quit(ctx);
        // A question about unsaved changes needs the window to be seen.
        if app.is_prompting() {
            app.visibility.hidden = false;
        }
        // A new question only: the user may minimize the window with one open.
        if minimized && app.is_prompting() && !asked {
            app.win.bring_to_front = true;
        }
        if minimized {
            restore(app, ctx);
        }
    }
    send_visibility(app, ctx);
}

/// Whether every window is minimized (or known to be covered): no frame of the
/// app is drawn then.
fn all_minimized(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        let windows = &i.raw.viewports;
        !windows.is_empty() && windows.values().all(|w| w.visible() == Some(false))
    })
}

/// Un-minimize the window something asked to bring to the front: the frame
/// that does it for a shown window is not drawn.
fn restore(app: &mut ShellApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.win.bring_to_front) {
        for command in [
            egui::ViewportCommand::Minimized(false),
            egui::ViewportCommand::Focus,
        ] {
            ctx.send_viewport_cmd_to(app.win.id, command);
        }
        ctx.request_repaint();
    }
}

/// Tell the window to hide or show, once per change.
pub(super) fn send_visibility(app: &mut ShellApp, ctx: &egui::Context) {
    if let Some(command) = app.visibility.command() {
        let visible = matches!(command, egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, command);
        if visible {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::Minimized(false),
            );
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
    }
}

/// Whether closing the last window should hide it instead of ending the app.
pub(super) fn keeps_running(app: &ShellApp) -> bool {
    !app.quitting
        && app
            .plugins
            .iter()
            .any(|p| p.enabled && p.plugin.keeps_running_on_close())
}

/// Hide the app's window; it keeps running.
pub(super) fn hide(app: &mut ShellApp) {
    app.visibility.hidden = true;
    // What closing normally keeps for the next start is kept now too: the
    // app may be ended from outside while hidden.
    app.persist();
}

/// Bring the window back, in front.
pub(super) fn show(app: &mut ShellApp) {
    app.visibility.hidden = false;
    app.win.bring_to_front = true;
}

/// Whether the window is hidden while the app runs on. For tests.
pub fn is_hidden(app: &ShellApp) -> bool {
    app.visibility.hidden
}
