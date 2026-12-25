//! Adds the files of the project that are dropped on the scene.

use asset_editor_types::{name_of, spawn};
use editor_api::egui::{Response, StrokeKind, Ui};
use editor_api::ui_kit::{size, tr_with, view};
use editor_api::{DraggedFile, PanelContext};
use engine_api::Spawn;
use engine_api::ecs::{ChildOf, Entity};
use glam::Vec3;
use scene_editor_types::{Projection, Ray};
use scene_types::Transform;

/// Where the ground is too far.
const FARTHEST: f32 = 1000.0;

/// Whether a file that can be an object is dragged over a widget.
pub fn is_target(response: &Response, ctx: &PanelContext) -> bool {
    let file = response.dnd_hover_payload::<DraggedFile>();
    file.is_some_and(|file| spawn(ctx.extensions, ctx.world, &file.path).is_some())
}

/// Adds the file that is dropped on a row of the hierarchy, below its entity.
pub fn drop_below(response: &Response, ctx: &mut PanelContext, parent: Option<Entity>) {
    let Some((name, mut object)) = take_dropped(response, ctx) else {
        return;
    };
    object = object.with(&Transform::default());
    if let Some(parent) = parent {
        object = object.with(&ChildOf(parent));
    }
    ctx.commands
        .run(tr_with("Add {name}", &[("name", &name)]), object);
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
    let Some((name, object)) = take_dropped(response, ctx) else {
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
    let place = Transform {
        translation,
        ..Transform::default()
    };
    let object = object.with(&place);
    ctx.commands
        .run(tr_with("Add {name}", &[("name", &name)]), object);
}

/// The name of the file, and the object that it becomes.
fn take_dropped(response: &Response, ctx: &PanelContext) -> Option<(String, Spawn)> {
    // Only taken by those that can use it.
    if !is_target(response, ctx) {
        return None;
    }
    let file = response.dnd_release_payload::<DraggedFile>()?;
    let object = spawn(ctx.extensions, ctx.world, &file.path)?;
    Some((name_of(&file.path).to_owned(), object))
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
