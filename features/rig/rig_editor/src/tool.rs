//! The tool that makes bones, one after the other.

use crate::actions::AddBone;
use editor_api::egui::{Key, PointerButton, Pos2, Ui};
use editor_api::ui_kit::{Icon, Theme, tr};
use editor_api::{Selection, WorldView};
use engine_api::ResourceMap;
use engine_api::ecs::{Entity, Resource};
use glam::Vec3;
use scene_editor_types::{Projection, ToolContext, ToolSettings, ViewTool, view_hint};
use scene_types::GlobalTransform;
use skeleton_types::Bone;

pub const ID: &str = "rig.bones";

/// How far a bone is when there is nothing in front of the eye to be as far as, for each unit of
/// the nearest distance that the eye sees: about where the user looks.
const USUAL_DEPTH: f32 = 100.0;

pub struct BoneTool;

/// The bone that follows the mouse. It is in the session, and it is given up when the view is
/// hidden.
#[derive(Resource, Clone, Debug, PartialEq)]
#[resource(id = "rig.new_bone")]
struct NewBone {
    /// The one that it goes on from.
    parent: Option<Entity>,
    /// Where that one starts, or a point as far from the eye as the new one must be.
    start: Vec3,
    /// The last one of the window where it was drawn. `None` if it just started.
    frame: Option<u64>,
}

/// Starts to add a bone after the selected one, or a new skeleton as far as what is selected.
///
/// # Arguments
///
/// * `world` - Where the bones are.
/// * `selection` - What the user selected.
/// * `session` - Remembers it until the user clicks.
pub fn start(world: WorldView, selection: &Selection, session: &mut ResourceMap) {
    let main = selection.main();
    let place = main.and_then(|entity| world.get::<GlobalTransform>(entity));
    session.insert(NewBone {
        parent: main.filter(|entity| world.get::<Bone>(*entity).is_some()),
        start: place.map(|place| place.position()).unwrap_or_default(),
        frame: None,
    });
}

impl ViewTool for BoneTool {
    fn id(&self) -> &'static str {
        ID
    }

    fn label(&self) -> &'static str {
        "Bones"
    }

    fn icon(&self) -> Icon {
        Icon::Bone
    }

    fn key(&self) -> Option<Key> {
        Some(Key::B)
    }

    fn order(&self) -> i32 {
        40
    }

    fn is_busy(&self, session: &ResourceMap) -> bool {
        session.get::<NewBone>().is_some()
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let new = ctx.session.remove::<NewBone>();
        let frame = ui.ctx().cumulative_frame_nr();
        let is_recent = |new: &NewBone| new.frame.is_none_or(|it| it + 1 >= frame);
        let Some(new) = new.filter(is_recent) else {
            let help = tr("Shift+B adds a bone after the selected one");
            view_hint(
                ui,
                ctx.view.rect,
                tr(self.label()),
                help,
                Theme::of(ui).muted,
            );
            return false;
        };
        follow_mouse(ui, ctx, new);
        true
    }
}

/// Shows the new bone under the mouse, then adds it once the user clicks.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `ctx` - Where to add it.
/// * `new` - What the user started.
fn follow_mouse(ui: &mut Ui, ctx: &mut ToolContext, new: NewBone) {
    ctx.commands.hold_shortcuts();
    let is_gone = |parent: Entity| !ctx.world.is_alive(parent);
    let is_canceled = ui.input(|input| {
        input.key_pressed(Key::Escape) || input.pointer.button_pressed(PointerButton::Secondary)
    });
    if is_canceled || new.parent.is_some_and(is_gone) {
        return;
    }
    let steps = ctx.session.get_or_default::<ToolSettings>().steps();
    let step = steps.map(|steps| steps.distance);
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let place = pointer.map(|pointer| place_at(ctx.projection, pointer, new.start, step));
    if let Some(place) = place {
        draw(ui, ctx, &new, place);
    }
    let is_accepted = ctx.view.clicked() || ui.input(|input| input.key_pressed(Key::Enter));
    let Some(place) = place.filter(|_| is_accepted) else {
        let help = tr("Click to place it, right click to cancel");
        view_hint(ui, ctx.view.rect, tr("New bone"), help, Theme::of(ui).muted);
        ctx.session.insert(NewBone {
            frame: Some(ui.ctx().cumulative_frame_nr()),
            ..new
        });
        return;
    };
    ctx.commands.act(&AddBone {
        parent: new.parent,
        place,
        name: None,
    });
}

/// The point of the world under the mouse, as far from the eye as another one. It is in the middle
/// of what the eye sees if the other one is behind it.
///
/// # Arguments
///
/// * `projection` - Where the points of the world are on the screen.
/// * `pointer` - The mouse.
/// * `other` - What gives the distance.
/// * `step` - Puts it on a grid with this size, in meters.
fn place_at(projection: &Projection, pointer: Pos2, other: Vec3, step: Option<f32>) -> Vec3 {
    let ray = projection.ray(pointer);
    let depth = -projection.eye().to_eye().transform_point3(other).z;
    let has_perspective = projection.eye_place().is_some();
    let depth = match has_perspective && depth <= ray.start {
        true => ray.start * USUAL_DEPTH,
        false => depth.max(ray.start),
    };
    let place = ray.origin + ray.direction * depth;
    step.map_or(place, |step| (place / step).round() * step)
}

/// Draws the bone that is not there yet.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `ctx` - Where the view is.
/// * `new` - What the user started.
/// * `place` - Where the mouse puts it.
fn draw(ui: &Ui, ctx: &ToolContext, new: &NewBone, place: Vec3) {
    const WIDTH: f32 = 2.0;
    const RADIUS: f32 = 4.0;
    let painter = ui.painter_at(ctx.view.rect);
    let color = Theme::of(ui).green;
    let line = new
        .parent
        .and_then(|_| ctx.projection.line([new.start, place]));
    if let Some(line) = line {
        painter.line_segment(line, (WIDTH, color));
    }
    if let Some(point) = ctx.projection.point(place) {
        painter.circle_filled(point, RADIUS, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::{Rect, pos2};
    use editor_api::{Lens, Viewpoint};
    use glam::{Affine3A, Quat};
    use std::f32::consts::PI;

    /// The first bone of a skeleton has nothing else to be as far as.
    #[test]
    fn a_bone_is_not_against_the_eye_when_the_origin_is_behind() {
        let eye = Vec3::Z * 10.0;
        let viewpoint = Viewpoint {
            place: Affine3A::from_rotation_translation(Quat::from_rotation_y(PI), eye),
            lens: Lens::Perspective { field_of_view: 1.0 },
            near: 0.06,
        };
        let area = Rect::from_min_max(Pos2::ZERO, pos2(800.0, 600.0));
        let projection = Projection::new(&viewpoint, area);
        let place = place_at(&projection, area.center(), Vec3::ZERO, None);
        assert!(place.distance(eye) > 1.0, "{place}");
        let ahead = place_at(&projection, area.center(), Vec3::Z * 14.0, None);
        assert!(ahead.abs_diff_eq(Vec3::Z * 14.0, 1e-3), "{ahead}");
    }
}
