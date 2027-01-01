use crate::motion::Motion;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Theme, view};
use glam::{Affine3A, Vec3};
use modeling_editor_types::Sketch;
use scene_editor_types::ToolContext;

/// Draws the axis that a movement is held to, and writes beside the mouse what it gives.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `motion` - How the mouse moved.
/// * `axes` - What gives the local axes.
/// * `value` - What the mouse gives now, or why the operation cannot be done.
pub fn show_motion(
    ui: &Ui,
    ctx: &ToolContext,
    motion: &Motion,
    axes: &Affine3A,
    value: Result<Option<String>, &str>,
) {
    let painter = ui.painter_at(ctx.view.rect);
    for (axis, line) in motion.held_axes(axes) {
        if let Some(line) = ctx.projection.line(line) {
            painter.line_segment(line, (1.5, view::AXES[axis]));
        }
    }
    let (text, ink) = match value {
        Err(error) => (Some(error.to_owned()), Theme::of(ui).error),
        Ok(_) if !motion.typed().is_empty() => {
            (Some(format!("{}|", motion.typed())), Sketch::STILL)
        }
        Ok(value) => (value.map(|value| with_axis(motion, &value)), Sketch::STILL),
    };
    if let Some(text) = text {
        Sketch::new(ui, ctx, ink).beside_mouse(motion.mouse(ui), &text);
    }
}

/// A value with the axis that it is along, if the movement is held to one.
///
/// # Arguments
///
/// * `motion` - The movement.
/// * `value` - What it gives.
fn with_axis(motion: &Motion, value: &str) -> String {
    const NAMES: [&str; 3] = ["X", "Y", "Z"];
    match motion.limit().filter(|limit| !limit.is_plane) {
        Some(limit) => format!("{} {value}", NAMES[limit.axis]),
        None => value.to_owned(),
    }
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
