//! Adds the files of the project that are dropped on the scene.

use asset_editor_types::{AddAsset, spawn};
use editor_api::egui::{Response, StrokeKind, Ui};
use editor_api::ui_kit::{size, view};
use editor_api::{DraggedFile, PanelContext};
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_editor_types::{Projection, Ray};

/// Where the ground is too far.
const FARTHEST: f32 = 1000.0;

/// Whether a file that can be an object is dragged over a widget.
///
/// # Arguments
///
/// * `response` - The widget that files are dropped on.
/// * `ctx` - What the panel can read and change.
pub fn is_target(response: &Response, ctx: &PanelContext) -> bool {
    let file = response.dnd_hover_payload::<DraggedFile>();
    file.is_some_and(|file| spawn(ctx.extensions, ctx.world, &file.path).is_some())
}

/// Adds the file that is dropped on a row of the hierarchy, below its entity.
///
/// # Arguments
///
/// * `response` - The widget that files are dropped on.
/// * `ctx` - What the panel can read and change.
/// * `parent` - The entity. `None` for the root of the scene.
pub fn drop_below(response: &Response, ctx: &mut PanelContext, parent: Option<Entity>) {
    if let Some(path) = take_dropped(response, ctx) {
        ctx.commands.act(&AddAsset {
            path,
            parent,
            ..AddAsset::default()
        });
    }
}

/// Adds the file that is dropped on the view, where the mouse is.
///
/// With a step, it still stays on what it is dropped on.
///
/// # Arguments
///
/// * `ui` - Any part of the view.
/// * `response` - The widget that files are dropped on.
/// * `projection` - How the view shows the world.
/// * `ctx` - What the panel can read and change.
/// * `step` - The step of the places. `None` to drop anywhere.
/// * `ahead` - How far to drop if there is nothing under the mouse, nor the ground.
/// * `distance` - Finds how far something is on the way of a ray.
pub fn drop_in_view(
    ui: &Ui,
    response: &Response,
    projection: &Projection,
    ctx: &mut PanelContext,
    step: Option<f32>,
    ahead: f32,
    distance: impl FnOnce(Ray) -> Option<f32>,
) {
    if is_target(response, ctx) {
        let line = (2.0, view::SELECTION);
        let painter = ui.painter();
        painter.rect_stroke(response.rect, size::PANEL_RADIUS, line, StrokeKind::Inside);
    }
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let Some(pointer) = pointer else {
        return;
    };
    let Some(path) = take_dropped(response, ctx) else {
        return;
    };
    let ray = projection.ray(pointer);
    let hit = distance(ray).or_else(|| to_ground(ray));
    let mut translation = ray.origin + ray.direction * hit.unwrap_or(ahead);
    if let Some(step) = step.filter(|step| *step > 0.0) {
        let stepped = (translation / step).round() * step;
        translation = match hit {
            Some(_) => stepped.with_y(translation.y),
            None => stepped,
        };
    }
    ctx.commands.act(&AddAsset {
        path,
        parent: None,
        translation,
    });
}

/// The path of the file, once it is dropped. Those that cannot be an object are left
/// for others.
///
/// # Arguments
///
/// * `response` - The widget that files are dropped on.
/// * `ctx` - What the panel can read and change.
fn take_dropped(response: &Response, ctx: &PanelContext) -> Option<String> {
    if !is_target(response, ctx) {
        return None;
    }
    let file = response.dnd_release_payload::<DraggedFile>()?;
    Some(file.path.clone())
}

/// How far the plane of the grid is on the way of a ray. `None` if the ray does not
/// meet it, or too far.
///
/// # Arguments
///
/// * `ray` - The ray, from the eye.
fn to_ground(ray: Ray) -> Option<f32> {
    let distance = -ray.origin.y / ray.direction.dot(Vec3::Y);
    let is_seen = distance.is_finite() && distance > ray.start;
    let length = distance * ray.direction.length();
    (is_seen && length < FARTHEST).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_is_only_found_ahead() {
        let ray = |direction| Ray {
            origin: Vec3::new(1.0, 2.0, 3.0),
            direction,
            start: 0.1,
        };
        assert_eq!(to_ground(ray(Vec3::new(0.0, -0.5, -1.0))), Some(4.0));
        for direction in [Vec3::NEG_Z, Vec3::Y, Vec3::new(0.0, -1e-4, -1.0)] {
            assert_eq!(to_ground(ray(direction)), None, "{direction}");
        }
    }
}
