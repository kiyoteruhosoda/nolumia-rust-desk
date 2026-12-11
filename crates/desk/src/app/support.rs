//! Free helpers of the shell: file dialog filters, tab drop geometry and feedback, the shell's own commands and the palette's filtering.

use super::*;

/// The commands under a menu node and its submenus, in the order the menus
/// show them.
/// The type every file dialog offers, matching any file.
pub(super) fn all_files() -> FileType {
    FileType::new(tr("すべてのファイル", "All files"), &["*"])
}

/// What the save dialog lists: the document's own types first, so its first one is picked
/// and a name typed without an extension gets it, then all files.
pub(super) fn save_filters(own: &[FileType]) -> Vec<FileType> {
    let mut filters = own.to_vec();
    filters.push(all_files());
    filters
}

pub(super) fn with_filters(mut dialog: rfd::FileDialog, filters: &[FileType]) -> rfd::FileDialog {
    for f in filters {
        dialog = dialog.add_filter(f.display_name(), &f.extensions);
    }
    dialog
}

pub(super) fn collect_menu_commands(node: &MenuNode, out: &mut Vec<usize>) {
    out.extend(node.commands.iter().copied());
    for child in &node.children {
        collect_menu_commands(child, out);
    }
}

/// What letting go at `at` would do: `at` is in `src`'s points, `screen` is
/// `src`'s own area, `others` the other windows with their indexes.
pub(super) fn drop_outcome(
    src: &ShellWindow,
    others: &[(usize, &ShellWindow)],
    front: egui::ViewportId,
    screen: egui::Rect,
    at: egui::Pos2,
) -> DropOutcome {
    if src.on_tab_bar(at) {
        return DropOutcome::Reorder {
            gap: src.insert_index(at.x),
        };
    }
    if screen.contains(at) {
        return DropOutcome::StayInside;
    }
    let Some(inner) = src.inner_rect else {
        return DropOutcome::StayInside;
    };
    let on_screen = inner.min + at.to_vec2();
    // Over another window: into its tab row, where it is let go if over the
    // row, else at the end. The one in front wins where they overlap.
    let mut under: Vec<&(usize, &ShellWindow)> = others
        .iter()
        .filter(|(_, w)| {
            w.outer_rect
                .or(w.inner_rect)
                .is_some_and(|r| r.contains(on_screen))
        })
        .collect();
    under.sort_by_key(|(_, w)| w.id != front);
    if let Some((window, target)) = under.first() {
        let gap = match target.inner_rect {
            Some(rect) if target.on_tab_bar(on_screen - rect.min.to_vec2()) => {
                target.insert_index(on_screen.x - rect.min.x)
            }
            _ => target.docs.len(),
        };
        return DropOutcome::ToWindow {
            window: *window,
            gap,
        };
    }
    // Over nothing of ours: a window of its own, under the pointer, the way
    // Sakura Editor does it. A window's only tab has nowhere to go.
    if src.docs.len() > 1 {
        DropOutcome::Split {
            pos: on_screen - egui::vec2(60.0, 12.0),
            size: inner.size(),
        }
    } else {
        DropOutcome::OnlyTab
    }
}

/// Where the bar for a gap in a tab row goes.
pub(super) fn gap_x(tabs: &[egui::Rect], gap: usize) -> Option<f32> {
    match (tabs.get(gap), tabs.last()) {
        (Some(next), _) => Some(next.left() - 3.0),
        (None, Some(last)) => Some(last.right() + 3.0),
        (None, None) => None,
    }
}

/// A thick bar with a cap at each end, so it reads as "here" at a glance.
pub(super) fn paint_gap_marker(
    painter: &egui::Painter,
    x: f32,
    y: egui::Rangef,
    color: egui::Color32,
) {
    painter.vline(x, y, egui::Stroke::new(3.0_f32, color));
    for (tip, dir) in [(y.min, 1.0), (y.max, -1.0)] {
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(x - 6.0, tip),
                egui::pos2(x + 6.0, tip),
                egui::pos2(x, tip + 7.0 * dir),
            ],
            color,
            egui::Stroke::NONE,
        ));
    }
}

/// A two-line note next to the pointer, inside a window.
#[expect(clippy::too_many_arguments, reason = "legacy")]
pub(super) fn pointer_note(
    ctx: &egui::Context,
    window: egui::ViewportId,
    at: egui::Pos2,
    heading: &str,
    detail: &str,
    color: egui::Color32,
) {
    egui::Area::new(egui::Id::unique("tab_drag_note").with(window))
        .order(egui::Order::Tooltip)
        .fixed_pos(at + egui::vec2(16.0, 14.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(320.0);
                ui.label(RichText::new(heading).strong().color(color));
                ui.label(RichText::new(detail).small().color(color));
            });
        });
}

/// The small window that follows the pointer outside the dragged tab's
/// window: what letting go there would do. It takes no clicks and no focus,
/// so the drag stays with the window it started in.
pub(super) fn show_drag_label(ctx: &egui::Context, label: &DragLabel) {
    let size = egui::vec2(300.0, 54.0);
    let builder = egui::ViewportBuilder::default()
        .with_title(tr("タブ", "Tab"))
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false)
        .with_mouse_passthrough(true)
        .with_position(label.pos)
        .with_inner_size(size);
    let label = label.clone();
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("desk_shell_tab_drag_label"),
        builder,
        move |ui, _| {
            let p = Palette::current(ui.ctx());
            let (fill, ink, heading) = match label.outcome {
                LabelKind::NewWindow => (
                    p.accent,
                    p.on_accent,
                    tr("⧉  新しい窓で開きます", "⧉  Opens in a new window"),
                ),
                LabelKind::AddToWindow => (
                    p.accent,
                    p.on_accent,
                    tr("＋  この窓に加えます", "＋  Adds to this window"),
                ),
                LabelKind::Nothing => (
                    p.raised,
                    p.ink_dim,
                    tr(
                        "⊘  ただ 1 つのタブなので何も起きません",
                        "⊘  Nothing happens: its only tab",
                    ),
                ),
            };
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(fill)
                        .inner_margin(egui::Margin::symmetric(12, 6)),
                )
                .show(ui, |ui| {
                    ui.label(RichText::new(heading).strong().color(ink));
                    ui.label(
                        RichText::new(theme::shorten_middle(&label.title, 40))
                            .small()
                            .color(ink),
                    );
                });
        },
    );
}

/// The first unsaved tab no plugin keeps across the app ending.
pub(super) fn first_to_ask(
    plugins: &mut [LoadedPlugin],
    docs: &mut [Box<dyn DocumentView>],
) -> Option<usize> {
    docs.iter_mut().position(|doc| {
        doc.is_dirty()
            && !plugins
                .iter_mut()
                .filter(|p| p.enabled)
                .any(|p| p.plugin.keeps_on_exit(doc.as_mut()))
    })
}

/// The gap a tab let go at `x` falls in: before the first tab whose middle
/// is to its right.
pub(super) fn insert_index(tabs: &[egui::Rect], x: f32) -> usize {
    tabs.iter().take_while(|r| r.center().x < x).count()
}

/// Where the tab at `index` ends up when the tab at `from` moves to `to`.
pub(super) fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

/// Shown over the whole window while files are dragged over it.
pub(super) fn drop_overlay(ctx: &egui::Context) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let p = Palette::current(ctx);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("file_drop_overlay"),
    ));
    let screen = ctx.content_rect();
    painter.rect_filled(screen, 0.0, theme::with_alpha(p.ground, 225));
    painter.rect_stroke(
        screen.shrink(10.0),
        5.0,
        egui::Stroke::new(2.0_f32, p.accent),
        egui::StrokeKind::Inside,
    );
    painter.text(
        screen.center(),
        egui::Align2::CENTER_CENTER,
        tr("ここに落とすと開きます", "Drop to open"),
        egui::FontId::new(26.0, egui::FontFamily::Name(theme::DISPLAY_FAMILY.into())),
        p.ink,
    );
}

pub(super) fn shell_commands() -> Vec<CommandSpec> {
    let mut commands = file_commands();
    commands.extend(view_commands());
    commands.extend(other_commands());
    commands
}

fn file_commands() -> Vec<CommandSpec> {
    use egui::{Key, Modifiers};
    let ctrl_shift = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    vec![
        CommandSpec::new("shell.new", tr("新規", "New"))
            .icon(nolumia_desk_ui::icons::FILE_PLUS)
            .menu("File")
            .shortcut(Shortcut::ctrl(Key::N)),
        CommandSpec::new("shell.open", tr("開く…", "Open…"))
            .icon(nolumia_desk_ui::icons::FOLDER_OPEN)
            .menu("File")
            .shortcut(Shortcut::ctrl(Key::O)),
        CommandSpec::new("shell.save", tr("保存", "Save"))
            .icon(nolumia_desk_ui::icons::FLOPPY_DISK)
            .menu("File")
            .shortcut(Shortcut::ctrl(Key::S)),
        CommandSpec::new("shell.save_as", tr("名前を付けて保存…", "Save as…"))
            .icon(nolumia_desk_ui::icons::FLOPPY_DISK_BACK)
            .menu("File")
            .shortcut(Shortcut::new(ctrl_shift, Key::S)),
        CommandSpec::new("shell.save_all", tr("すべて保存", "Save all"))
            .menu("File")
            .shortcut(Shortcut::new(
                Modifiers::COMMAND.plus(Modifiers::ALT),
                Key::S,
            )),
        CommandSpec::new(
            "shell.reload",
            tr("ディスクから読み直す", "Reload from disk"),
        )
        .icon(nolumia_desk_ui::icons::ARROWS_CLOCKWISE)
        .menu("File")
        .shortcut(Shortcut::plain(Key::F5)),
        CommandSpec::new("shell.close_tab", tr("タブを閉じる", "Close tab"))
            .icon(nolumia_desk_ui::icons::X)
            .menu("File")
            .shortcut(Shortcut::ctrl(Key::W)),
    ]
}

fn view_commands() -> Vec<CommandSpec> {
    use egui::{Key, Modifiers};
    let ctrl_shift = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    vec![
        CommandSpec::new(
            "shell.toggle_panel",
            tr("サイドパネルの表示・非表示", "Show or hide side panel"),
        )
        .icon(nolumia_desk_ui::icons::SIDEBAR_SIMPLE)
        .menu("View")
        .shortcut(Shortcut::ctrl(Key::Backslash))
        .hint("Ctrl+\\"),
        CommandSpec::new(
            "shell.toggle_sidebar",
            tr("サイドバーの表示・非表示", "Show or hide sidebar"),
        )
        .icon(nolumia_desk_ui::icons::SIDEBAR)
        .menu("View")
        .shortcut(Shortcut::new(ctrl_shift, Key::E))
        .hint("Ctrl+Shift+E"),
        CommandSpec::new("shell.settings", tr("設定…", "Settings…"))
            .icon(nolumia_desk_ui::icons::GEAR)
            .menu("View")
            .shortcut(Shortcut::ctrl(Key::Comma))
            .hint("Ctrl+,"),
        CommandSpec::new("shell.show_whitespace", tr("空白を表示", "Show whitespace"))
            .icon(nolumia_desk_ui::icons::DOT_OUTLINE)
            .on_toolbar()
            .menu("View"),
        CommandSpec::new(
            "shell.show_line_endings",
            tr("改行を表示", "Show line endings"),
        )
        .icon(nolumia_desk_ui::icons::ARROW_ELBOW_DOWN_LEFT)
        .on_toolbar()
        .menu("View"),
        CommandSpec::new(
            "shell.show_control_chars",
            tr("制御文字を表示", "Show control characters"),
        )
        .icon(nolumia_desk_ui::icons::CODE)
        .menu("View"),
        CommandSpec::new(
            "shell.show_invalid_bytes",
            tr("不正なバイトを表示", "Show invalid bytes"),
        )
        .icon(nolumia_desk_ui::icons::WARNING_OCTAGON)
        .menu("View"),
    ]
}

/// Tabs, the palette, and what only the palette and the View menu's own entries offer.
fn other_commands() -> Vec<CommandSpec> {
    use egui::{Key, Modifiers};
    let ctrl_shift = Modifiers::COMMAND.plus(Modifiers::SHIFT);
    vec![
        CommandSpec::new("shell.next_tab", tr("次のタブ", "Next tab"))
            .shortcut(Shortcut::ctrl(Key::Tab)),
        CommandSpec::new("shell.prev_tab", tr("前のタブ", "Previous tab"))
            .shortcut(Shortcut::new(ctrl_shift, Key::Tab)),
        CommandSpec::new("shell.palette", tr("コマンド…", "Commands…"))
            .shortcut(Shortcut::new(ctrl_shift, Key::P)),
        CommandSpec::new(
            "shell.theme.system",
            tr("テーマ: システムに合わせる", "Theme: System"),
        ),
        CommandSpec::new("shell.theme.dark", tr("テーマ: ダーク", "Theme: Dark")),
        CommandSpec::new("shell.theme.light", tr("テーマ: ライト", "Theme: Light")),
        CommandSpec::new("shell.about", tr("このアプリについて", "About")),
        CommandSpec::new("shell.quit", tr("終了", "Quit"))
            .menu("File")
            .shortcut(Shortcut::ctrl(Key::Q)),
        CommandSpec::new(
            "shell.lang.auto",
            tr("言語: システムに合わせる", "Language: same as the system"),
        ),
        CommandSpec::new("shell.lang.ja", tr("言語: 日本語", "Language: Japanese")),
        CommandSpec::new("shell.lang.en", tr("言語: 英語", "Language: English")),
    ]
}

pub(super) fn chord_text(ctx: &egui::Context, chord: Shortcut) -> String {
    ctx.format_shortcut(&egui::KeyboardShortcut::new(chord.modifiers, chord.key))
}

/// Commands matching `query`: title starts first, then title or id contains.
pub(super) fn filter_commands(commands: &[CommandSpec], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let mut scored: Vec<(u8, usize)> = commands
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let title = c.title.to_lowercase();
            let score = if q.is_empty() || title.starts_with(&q) {
                0
            } else if title.contains(&q) {
                1
            } else if c.id.to_lowercase().contains(&q) {
                2
            } else {
                return None;
            };
            Some((score, i))
        })
        .collect();
    scored.sort_by_key(|&(score, i)| (score, i));
    scored.into_iter().map(|(_, i)| i).collect()
}

pub(super) fn step_cursor(cursor: usize, len: usize, down: bool, up: bool) -> usize {
    if len == 0 {
        return 0;
    }
    let cursor = cursor.min(len - 1);
    match (down, up) {
        (true, false) => (cursor + 1) % len,
        (false, true) => (cursor + len - 1) % len,
        _ => cursor,
    }
}
