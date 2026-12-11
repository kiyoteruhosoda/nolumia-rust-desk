//! Settings ▸ Updates: this copy's version, where updating stands, when it last checked, the switch
//! for downloading on its own, the buttons, and what changed in the new version.

use std::time::SystemTime;

use nolumia_desk::{Cx, Plugin, tr, trf};

use crate::ago;
use crate::plugin::{Status, UpdatePlugin};

pub(crate) fn settings(plugin: &mut UpdatePlugin, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    egui::Grid::new("update_settings")
        .num_columns(2)
        .spacing([18.0, 9.0])
        .show(ui, |ui| rows(plugin, ui));
    buttons(plugin, ui, cx);
    notes(plugin, ui);
}

fn rows(plugin: &mut UpdatePlugin, ui: &mut egui::Ui) {
    ui.label(tr("この版", "This copy"));
    ui.label(match &plugin.installed {
        Some(v) => trf(format!("{v}（入れたもの）"), format!("{v}, installed")),
        None => tr(
            "手で組み立てた版（更新できません）",
            "Built by hand: cannot update itself",
        )
        .into(),
    });
    ui.end_row();

    ui.label(tr("状態", "Status"));
    ui.horizontal(|ui| {
        if plugin.working() {
            ui.spinner();
        }
        ui.label(plugin.describe());
    });
    ui.end_row();

    ui.label(tr("最後に確かめた", "Last checked"));
    ui.label(last_checked(plugin.schedule.at));
    ui.end_row();

    ui.label(tr("ダウンロード", "Download"));
    ui.checkbox(
        &mut plugin.auto_download,
        tr(
            "新しい版を見つけたら自動でダウンロードする（入るのは閉じたとき）",
            "Download new versions on their own (they install when the app closes)",
        ),
    );
    ui.end_row();
}

fn last_checked(at: Option<SystemTime>) -> String {
    match at.and_then(|t| SystemTime::now().duration_since(t).ok()) {
        Some(since) => ago(since.as_secs()),
        None => tr("まだ", "Not yet").into(),
    }
}

/// Each button runs the command of the same name.
fn buttons(plugin: &mut UpdatePlugin, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
    let busy = plugin.busy();
    let signed_out = plugin.auth.is_some() && !plugin.signed_in;
    let mut offered: Vec<(&str, &str)> = Vec::new();
    if signed_out {
        offered.push(("update.sign_in", tr("ログイン…", "Sign in…")));
    } else {
        offered.push(("update.check", tr("今すぐ確認", "Check now")));
    }
    if matches!(plugin.status, Status::Available(_) | Status::Failed(_)) && plugin.found.is_some() {
        offered.push(("update.download", tr("ダウンロード", "Download")));
    }
    if plugin.is_ready() {
        offered.push((
            "update.install",
            tr("今すぐ再起動して入れる", "Restart to update now"),
        ));
    }
    if plugin.auth.is_some() && plugin.signed_in {
        offered.push(("update.sign_out", tr("ログインを解除", "Sign out")));
    }
    let mut clicked = None;
    ui.horizontal(|ui| {
        for (id, title) in offered {
            if ui.add_enabled(!busy, egui::Button::new(title)).clicked() {
                clicked = Some(id);
            }
        }
    });
    if let Some(id) = clicked {
        plugin.run_command(id, cx);
    }
}

/// The new version's release notes, as the feed gives them.
fn notes(plugin: &UpdatePlugin, ui: &mut egui::Ui) {
    let Some(found) = plugin.found.as_ref().filter(|f| !f.notes.is_empty()) else {
        return;
    };
    ui.add_space(6.0);
    let title = trf(
        format!("{} の変更点", found.version),
        format!("What's new in {}", found.version),
    );
    egui::CollapsingHeader::new(title)
        .id_salt("update_notes")
        .default_open(true)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| ui.label(found.notes.as_str()));
        });
}
