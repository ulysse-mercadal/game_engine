//! The curves, on the left of the keys.

use crate::edit::Edit;
use crate::session::{CurveSet, Session};
use crate::shown::{Channel, Row, RowKind, Shown};
use editor_api::PanelContext;
use editor_api::egui::{Color32, Key, Rect, Response, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Entry, Icon, Theme, TreeRow, context_menu, icon_button, size, tr};

/// Of each button on the right of a line.
const BUTTON: f32 = size::ROW;

/// Color of a curve, and of its line.
pub fn color(theme: &Theme, channel: &Channel) -> Color32 {
    let axis = theme.axes.get(channel.curve.target.channel as usize);
    match channel.is_alone {
        true => theme.warning,
        false => axis.copied().unwrap_or(theme.secondary),
    }
}

/// Draws a line. In the graph, an eye hides its curves.
pub fn row(
    ui: &mut Ui,
    area: Rect,
    ctx: &mut PanelContext,
    session: &mut Session,
    shown: &Shown,
    row: &Row,
    has_eyes: bool,
) {
    let theme = Theme::of(ui);
    let channels = &shown.channels[row.channels.clone()];
    let set = curve_set(channels);
    let all = |is: fn(&Channel) -> bool| channels.iter().all(is);
    let (is_muted, is_locked) = (all(|it| it.curve.is_muted), all(|it| it.curve.is_locked));
    let is_in = |set: &CurveSet| {
        let mut channels = channels.iter();
        channels.all(|it| set.contains(it.entity, &it.curve.target))
    };
    // Another panel can show the same line.
    let id = ui.scope_id().with(row.id);
    let mut inside = ui.new_child(UiBuilder::new().max_rect(area).id_salt(row.id));
    let buttons = area.with_min_x(area.right() - 2.0 * BUTTON);
    let line = area.with_max_x(buttons.left());
    let mut line_ui = inside.new_child(UiBuilder::new().max_rect(line));
    let response = TreeRow {
        depth: row.depth.saturating_sub(1),
        icon: row.icon,
        label: &row.label,
        is_open: (!matches!(row.kind, RowKind::Channel(_))).then_some(row.is_open),
        is_selected: is_in(&session.curves),
        is_hovered: false,
        is_target: false,
        is_dimmed: is_muted,
        is_visible: has_eyes.then(|| !is_in(&session.hidden)),
    }
    .show(&mut line_ui, id);
    if let (RowKind::Channel(_), [channel]) = (row.kind, channels) {
        let mark = line.with_max_x(line.left() + 3.0).shrink2(vec2(0.0, 4.0));
        let color = color(theme, channel);
        ui.painter().rect_filled(mark, 1.5, color);
    }
    if response.is_toggled && !session.folded.remove(&row.id) {
        session.folded.insert(row.id);
    }
    if response.is_eye_clicked {
        let is_hidden = !is_in(&session.hidden);
        set_all(&mut session.hidden, channels, is_hidden);
    }
    if response.row.clicked() {
        choose(ui, session, channels, is_in(&session.curves), row.kind);
    }
    let mut buttons = inside.new_child(UiBuilder::new().max_rect(buttons));
    buttons.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let action = if is_muted { tr("Unmute") } else { tr("Mute") };
        let icon = if is_muted { Icon::Remove } else { Icon::Check };
        if icon_button(ui, icon, &format!("{action} {}", row.label)).clicked() {
            let label = tr("Mute curves");
            change(ctx, session, &set, label, |it| it.is_muted = !is_muted);
        }
        let action = if is_locked { tr("Unlock") } else { tr("Lock") };
        let name = format!("{action} {}", row.label);
        let is_discreet = !is_locked && !ui.rect_contains_pointer(area);
        ui.scope(|ui| {
            if is_discreet {
                ui.set_opacity(0.25);
            }
            if icon_button(ui, Icon::Lock, &name).clicked() {
                let label = tr("Lock curves");
                change(ctx, session, &set, label, |it| it.is_locked = !is_locked);
            }
        });
    });
    row_menu(ctx, session, channels, &set, &response.row);
}

fn row_menu(
    ctx: &mut PanelContext,
    session: &mut Session,
    channels: &[Channel],
    set: &CurveSet,
    row: &Response,
) {
    context_menu(row, |ui| {
        if Entry::new(tr("Select its keys")).show(ui).clicked() {
            select_keys(session, channels);
        }
        let delete = Entry::new(tr("Delete the curves")).icon(Icon::Delete);
        if delete.show(ui).clicked() {
            delete_curves(ctx, session, set);
        }
    });
    if row.double_clicked() {
        select_keys(session, channels);
    }
}

/// Removes the selected curves, when the mouse is over the list. Returns whether the key was
/// for it.
pub fn delete_key(ui: &Ui, area: Rect, ctx: &mut PanelContext, session: &mut Session) -> bool {
    if session.curves.is_empty() || !ui.rect_contains_pointer(area) || ui.ctx().text_edit_focused()
    {
        return false;
    }
    let is_pressed = ui.input_mut(|input| {
        let none = editor_api::egui::Modifiers::NONE;
        input.modifiers.is_none()
            && [Key::X, Key::Delete, Key::Backspace]
                .into_iter()
                .any(|key| input.consume_key(none, key))
    });
    if is_pressed {
        let chosen = session.curves.clone();
        delete_curves(ctx, session, &chosen);
    }
    is_pressed
}

fn delete_curves(ctx: &mut PanelContext, session: &mut Session, chosen: &CurveSet) {
    let mut edit = Edit::of_curves(ctx.world, chosen, &session.keys);
    edit.delete_curves(chosen);
    edit.run(ctx.world, ctx.commands, session, tr("Delete curves"));
}

fn change(
    ctx: &mut PanelContext,
    session: &mut Session,
    chosen: &CurveSet,
    label: &str,
    change: impl FnMut(&mut animation_types::Curve),
) {
    let mut edit = Edit::of_curves(ctx.world, chosen, &session.keys);
    edit.change_curves(chosen, change);
    edit.run(ctx.world, ctx.commands, session, label);
}

fn curve_set(channels: &[Channel]) -> CurveSet {
    let mut set = CurveSet::default();
    set_all(&mut set, channels, true);
    set
}

fn set_all(set: &mut CurveSet, channels: &[Channel], is_in: bool) {
    for channel in channels {
        set.set(channel.entity, &channel.curve.target, is_in);
    }
}

/// Selects the curves of a line. Shift or the command key keeps the others.
fn choose(ui: &Ui, session: &mut Session, channels: &[Channel], was_in: bool, kind: RowKind) {
    let is_added = ui.input(|input| input.modifiers.shift || input.modifiers.command);
    if !is_added {
        session.curves = CurveSet::default();
    }
    // The whole list is the same as no curve in particular.
    if kind != RowKind::Summary || is_added {
        set_all(&mut session.curves, channels, !(is_added && was_in));
    }
}

fn select_keys(session: &mut Session, channels: &[Channel]) {
    session.keys.clear();
    for channel in channels {
        for index in 0..channel.curve.keys.len() {
            let target = &channel.curve.target;
            session.keys.add(channel.entity, target, index);
        }
    }
}
