//! The frames, written above the keys.

use crate::axis::Axis;
use crate::session::Session;
use animation_types::Timeline;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Align2, CursorIcon, FontId, Painter, Rect, Sense, Ui, pos2, vec2};
use editor_api::ui_kit::{Theme, line_text, semibold, tr};

pub const HEIGHT: f32 = 24.0;
/// Between the numbers.
const GAP: f32 = 48.0;

/// The numbers of the frames. The user drags it to look at another moment. The command
/// key goes between two frames.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `area` - Where the ruler is.
/// * `time` - The frames that the area shows.
/// * `timeline` - The length of the animation.
/// * `session` - What the panels remember.
pub fn ruler(ui: &mut Ui, area: Rect, time: &Axis, timeline: &Timeline, session: &mut Session) {
    let theme = Theme::of(ui);
    let id = ui.scope_id().with("ruler");
    let response = ui.interact(area, id, Sense::click_and_drag());
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(Role::Slider);
        node.set_label(tr("Current frame"));
        node.set_numeric_value(f64::from(session.frame));
    });
    let mouse = response.interact_pointer_pos();
    if let Some(mouse) =
        mouse.filter(|_| response.is_pointer_button_down_on() || response.clicked())
    {
        let frame = time.number(mouse.x - area.left());
        let is_free = ui.input(|input| input.modifiers.command);
        session.go_to(if is_free { frame } else { frame.round() });
    }
    let mut inside = ui.new_child(editor_api::egui::UiBuilder::new().max_rect(area));
    inside.set_clip_rect(area.intersect(ui.clip_rect()));
    inside.painter().rect_filled(area, 0.0, theme.header);
    shade_outside(inside.painter(), area, time, timeline, theme);
    frame_numbers(&inside, area, time, theme);
    current_frame(&inside, area, time, session, theme);
    response.on_hover_cursor(CursorIcon::ResizeHorizontal);
}

/// The number of some frames.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `area` - Where the ruler is.
/// * `time` - The frames that the area shows.
/// * `theme` - The colors of the editor.
fn frame_numbers(ui: &Ui, area: Rect, time: &Axis, theme: &Theme) {
    let (marks, _) = time.marks(area.width(), GAP, 1.0);
    for frame in marks {
        let x = area.left() + time.place(frame);
        let place = Rect::from_center_size(pos2(x, area.center().y), vec2(GAP, area.height()));
        let font = FontId::monospace(10.0);
        let text = format!("{frame:.0}");
        line_text(ui, place, &text, font, theme.muted, Align2::CENTER_CENTER);
    }
}

/// The number of the current frame, over the others.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `area` - Where the ruler is.
/// * `time` - The frames that the area shows.
/// * `session` - What the panels remember.
/// * `theme` - The colors of the editor.
fn current_frame(ui: &Ui, area: Rect, time: &Axis, session: &Session, theme: &Theme) {
    let text = format!("{:.0}", session.frame.floor());
    let width = 16.0 + 7.0 * text.len() as f32;
    let center = pos2(area.left() + time.place(session.frame), area.center().y);
    let mark = Rect::from_center_size(center, vec2(width, 18.0));
    ui.painter().rect_filled(mark, 9.0, theme.green);
    let font = semibold(11.0);
    line_text(ui, mark, &text, font, theme.on_green, Align2::CENTER_CENTER);
}

/// Lines below the ruler, behind the keys.
///
/// # Arguments
///
/// * `painter` - What draws it.
/// * `area` - Where the keys are.
/// * `time` - The frames that the area shows.
/// * `timeline` - The length of the animation.
/// * `theme` - The colors of the editor.
pub fn columns(painter: &Painter, area: Rect, time: &Axis, timeline: &Timeline, theme: &Theme) {
    let (marks, _) = time.marks(area.width(), GAP, 1.0);
    for frame in marks {
        let x = area.left() + time.place(frame);
        painter.vline(x, area.y_range(), (1.0, theme.thin_line));
    }
    shade_outside(painter, area, time, timeline, theme);
}

/// The current moment, over the keys.
///
/// # Arguments
///
/// * `painter` - What draws it.
/// * `area` - Where the keys are.
/// * `time` - The frames that the area shows.
/// * `session` - What the panels remember.
/// * `theme` - The colors of the editor.
pub fn playhead(painter: &Painter, area: Rect, time: &Axis, session: &Session, theme: &Theme) {
    let x = area.left() + time.place(session.frame);
    painter.vline(x, area.y_range(), (1.5, theme.green));
}

/// Darkens the frames out of the animation.
///
/// # Arguments
///
/// * `painter` - What draws it.
/// * `area` - Where to draw.
/// * `time` - The frames that the area shows.
/// * `timeline` - The length of the animation.
/// * `theme` - The colors of the editor.
fn shade_outside(painter: &Painter, area: Rect, time: &Axis, timeline: &Timeline, theme: &Theme) {
    let [start, end] = [timeline.start, timeline.end];
    let place = |frame: i32| area.left() + time.place(frame as f32);
    let color = theme.background.gamma_multiply(0.35);
    for outside in [
        area.with_max_x(place(start).min(area.right())),
        area.with_min_x(place(end).max(area.left())),
    ] {
        if outside.is_positive() {
            painter.rect_filled(outside, 0.0, color);
        }
    }
}
