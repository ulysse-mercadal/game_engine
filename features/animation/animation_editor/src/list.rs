//! The curves, on the left of the keys.

use crate::curve_actions::{ChangeCurves, CurveOf, DeleteCurves};
use crate::session::{CurveSet, Session};
use crate::shown::{Channel, Row, RowKind, Shown};
use editor_api::PanelContext;
use editor_api::egui::{Color32, Key, Rect, Response, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Entry, Icon, Theme, TreeRow, context_menu, icon_button, size, tr};

/// Of each button on the right of a line.
const BUTTON: f32 = size::ROW;

/// Color of a curve, and of its line.
///
/// # Arguments
///
/// * `theme` - The colors of the editor.
/// * `channel` - The curve.
pub fn color(theme: &Theme, channel: &Channel) -> Color32 {
    let axis = theme.axes.get(channel.curve.target.channel as usize);
    match channel.is_alone {
        true => theme.warning,
        false => axis.copied().unwrap_or(theme.secondary),
    }
}

/// Draws a line. In the graph, an eye hides its curves.
///
/// Its parts have ids of their own in each panel, since another one can show the same
/// line.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `area` - Where the line is.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
/// * `shown` - What the panel lists.
/// * `row` - The line.
/// * `has_eyes` - Whether an eye hides its curves, as in the graph.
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
    let buttons = inside.new_child(UiBuilder::new().max_rect(buttons));
    row_buttons(buttons, area, ctx, &set, row, [is_muted, is_locked]);
    row_menu(ctx, session, channels, &set, &response.row);
}

/// The buttons of a line, which mute and lock its curves. The one that locks them is discreet
/// until the mouse is over the line, unless they are locked.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `area` - Where the line is.
/// * `ctx` - What the panel can read and change.
/// * `curves` - The curves of the line.
/// * `row` - The line.
/// * `is` - Whether all its curves are muted, then whether they are locked.
fn row_buttons(
    mut ui: Ui,
    area: Rect,
    ctx: &mut PanelContext,
    curves: &CurveSet,
    row: &Row,
    is: [bool; 2],
) {
    let [is_muted, is_locked] = is;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let action = if is_muted { tr("Unmute") } else { tr("Mute") };
        let icon = if is_muted { Icon::Remove } else { Icon::Check };
        if icon_button(ui, icon, &format!("{action} {}", row.label)).clicked() {
            ctx.commands.act(&ChangeCurves {
                curves: CurveOf::list(curves),
                is_muted: Some(!is_muted),
                ..ChangeCurves::default()
            });
        }
        let action = if is_locked { tr("Unlock") } else { tr("Lock") };
        let name = format!("{action} {}", row.label);
        let is_discreet = !is_locked && !ui.rect_contains_pointer(area);
        ui.scope(|ui| {
            if is_discreet {
                ui.set_opacity(0.25);
            }
            if icon_button(ui, Icon::Lock, &name).clicked() {
                ctx.commands.act(&ChangeCurves {
                    curves: CurveOf::list(curves),
                    is_locked: Some(!is_locked),
                    ..ChangeCurves::default()
                });
            }
        });
    });
}

/// The menu of a line. A double click selects its keys too.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
/// * `channels` - The curves of the line.
/// * `set` - The same curves.
/// * `row` - The line, with what the mouse does on it.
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
            let curves = CurveOf::list(set);
            ctx.commands.act(&DeleteCurves { curves });
        }
    });
    if row.double_clicked() {
        select_keys(session, channels);
    }
}

/// Removes the selected curves, when the mouse is over the list. Returns whether the key was
/// for it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `area` - Where the list is.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
pub fn delete_key(ui: &Ui, area: Rect, ctx: &mut PanelContext, session: &Session) -> bool {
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
        let curves = CurveOf::list(&session.curves);
        ctx.commands.act(&DeleteCurves { curves });
    }
    is_pressed
}

/// The curves of some channels.
///
/// # Arguments
///
/// * `channels` - The channels.
fn curve_set(channels: &[Channel]) -> CurveSet {
    let mut set = CurveSet::default();
    set_all(&mut set, channels, true);
    set
}

/// Adds the curves of some channels, or removes them.
///
/// # Arguments
///
/// * `set` - The curves that change.
/// * `channels` - The channels.
/// * `is_in` - Whether to add them.
fn set_all(set: &mut CurveSet, channels: &[Channel], is_in: bool) {
    for channel in channels {
        set.set(channel.entity, &channel.curve.target, is_in);
    }
}

/// Selects the curves of a line. Shift or the command key keeps the others.
///
/// A click on the line of the whole list selects no curve: new keys then go to all of them,
/// as if all were selected.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `session` - What the panels remember.
/// * `channels` - The curves of the line.
/// * `was_in` - Whether all its curves were selected.
/// * `kind` - What the line is for.
fn choose(ui: &Ui, session: &mut Session, channels: &[Channel], was_in: bool, kind: RowKind) {
    let is_added = ui.input(|input| input.modifiers.shift || input.modifiers.command);
    if !is_added {
        session.curves = CurveSet::default();
    }
    if kind != RowKind::Summary || is_added {
        set_all(&mut session.curves, channels, !(is_added && was_in));
    }
}

/// Selects every key of some curves, and only those.
///
/// # Arguments
///
/// * `session` - What the panels remember.
/// * `channels` - The curves.
fn select_keys(session: &mut Session, channels: &[Channel]) {
    session.keys.clear();
    for channel in channels {
        for index in 0..channel.curve.keys.len() {
            let target = &channel.curve.target;
            session.keys.add(channel.entity, target, index);
        }
    }
}
