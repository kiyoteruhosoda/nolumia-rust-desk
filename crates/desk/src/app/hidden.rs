//! Running on with the window hidden: when a plugin keeps the app running
//! after its last window closes ([`Plugin::keeps_running_on_close`], a tray
//! icon), closing hides the window, and only [`Action::Quit`] ends the app.
//!
//! While hidden, eframe calls only [`eframe::App::logic`], so everything the
//! app must still do without a window happens here: later launches' files
//! (they bring the window back), plugins' frames, and what they ask for.

use super::*;

/// Every frame, shown or hidden. Only does work while hidden: a shown window
/// does it all in [`ShellApp::frame`].
pub(super) fn logic(app: &mut ShellApp, ctx: &egui::Context) {
    if app.visibility.hidden && !app.exiting {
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
    }
    send_visibility(app, ctx);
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
