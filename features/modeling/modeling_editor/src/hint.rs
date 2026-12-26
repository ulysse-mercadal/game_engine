use crate::motion::Motion;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Theme, tr, view};
use glam::{Affine3A, Vec3};
use scene_editor_types::{ToolContext, view_hint};

/// Tells what happens at the bottom of the view, and draws the axis that is held.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `motion` - How the mouse moved.
/// * `label` - The name of the operation, in English.
/// * `place` - Where the object is.
/// * `error` - Why the operation cannot be done now.
pub fn show_motion(
    ui: &mut Ui,
    ctx: &ToolContext,
    motion: &Motion,
    label: &'static str,
    place: &Affine3A,
    error: Option<&str>,
) {
    const NAMES: [&str; 3] = ["X", "Y", "Z"];
    let area = ctx.view.rect;
    let painter = ui.painter_at(area);
    let mut text = tr(label).to_owned();
    for (axis, line) in motion.held_axes(place) {
        text = format!("{text}  {}", NAMES[axis]);
        if let Some(line) = ctx.projection.line(line) {
            painter.line_segment(line, (1.0, view::AXES[axis]));
        }
    }
    if !motion.typed().is_empty() {
        text = format!("{text}  {}", motion.typed());
    }
    let theme = Theme::of(ui);
    let help = match motion.is_held() {
        true => tr("Release to accept, right click to cancel"),
        false => tr("Click to accept, right click to cancel"),
    };
    let (second, ink) = match error {
        Some(error) => (error, theme.error),
        None => (help, theme.muted),
    };
    view_hint(ui, area, &text, second, ink);
}

/// Marks the point that a movement stops on.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `target` - The point, in the world. `None` if there is none.
pub fn show_target(ui: &Ui, ctx: &ToolContext, target: Option<Vec3>) {
    const RADIUS: f32 = 7.0;
    if let Some(point) = target.and_then(|target| ctx.projection.point(target)) {
        let painter = ui.painter_at(ctx.view.rect);
        painter.circle_stroke(point, RADIUS, (3.0, view::ON_AXIS));
        painter.circle_stroke(point, RADIUS, (1.5, view::SELECTION));
    }
}
