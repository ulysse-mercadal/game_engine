//! Adds the files of the project that are dropped on the scene.

use crate::actions::AddFile;
use asset_editor_types::spawn;
use editor_api::egui::{Response, StrokeKind, Ui};
use editor_api::ui_kit::{size, view};
use editor_api::{DraggedFile, PanelContext};
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_editor_types::{Projection, Ray};

/// Where the ground is too far.
const FARTHEST: f32 = 1000.0;

/// Whether a file that can be an object is dragged over a widget.
pub fn is_target(response: &Response, ctx: &PanelContext) -> bool {
    let file = response.dnd_hover_payload::<DraggedFile>();
    file.is_some_and(|file| spawn(ctx.extensions, ctx.world, &file.path).is_some())
}

/// Adds the file that is dropped on a row of the hierarchy, below its entity.
pub fn drop_below(response: &Response, ctx: &mut PanelContext, parent: Option<Entity>) {
    if let Some(path) = take_dropped(response, ctx) {
        ctx.commands.act(&AddFile {
            path,
            parent,
            ..AddFile::default()
        });
    }
}

/// Adds the file that is dropped on the view, where the mouse is. `distance` finds what
/// is on the way of a ray, and `ahead` is where to drop if there is nothing, nor the ground.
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
            // It stays on what it is dropped on.
            Some(_) => stepped.with_y(translation.y),
            None => stepped,
        };
    }
    ctx.commands.act(&AddFile {
        path,
        parent: None,
        translation,
    });
}

/// The path of the file, once it is dropped.
fn take_dropped(response: &Response, ctx: &PanelContext) -> Option<String> {
    // Only taken by those that can use it.
    if !is_target(response, ctx) {
        return None;
    }
    let file = response.dnd_release_payload::<DraggedFile>()?;
    Some(file.path.clone())
}

/// Distance to the plane of the grid.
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
