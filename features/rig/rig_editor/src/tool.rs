//! The tool that makes bones, one after the other.

use editor_api::egui::{Key, PointerButton, Pos2, Ui};
use editor_api::ui_kit::{Icon, Theme, tr};
use editor_api::{Selection, WorldView};
use engine_api::ResourceMap;
use engine_api::ecs::{Entity, Resource};
use glam::Vec3;
use rig_types::AddBone;
use scene_editor_types::{Projection, ToolContext, ToolSettings, ViewTool, view_hint};
use scene_types::GlobalTransform;
use skeleton_types::Bone;

pub const ID: &str = "rig.bones";

/// Starts a bone that follows the mouse until the user clicks.
const ADD: Key = Key::E;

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
/// * `world` - where the bones are
/// * `selection` - what the user selected
/// * `session` - remembers it until the user clicks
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

    fn uses_key(&self, key: Key, session: &ResourceMap) -> bool {
        key == ADD || self.is_busy(session)
    }

    fn is_busy(&self, session: &ResourceMap) -> bool {
        session.get::<NewBone>().is_some()
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ToolContext) -> bool {
        let is_typing = ui.ctx().egui_wants_keyboard_input();
        let is_asked = ctx.view.hovered() && ui.input(|input| input.key_pressed(ADD));
        if is_asked && !is_typing && !self.is_busy(ctx.session) {
            start(ctx.world, ctx.selection, ctx.session);
        }
        let new = ctx.session.remove::<NewBone>();
        let frame = ui.ctx().cumulative_frame_nr();
        let is_recent = |new: &NewBone| new.frame.is_none_or(|it| it + 1 >= frame);
        let Some(new) = new.filter(is_recent) else {
            let help = tr("E adds a bone after the selected one");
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
/// * `ui` - what draws it
/// * `ctx` - where to add it
/// * `new` - what the user started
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
    let bone = AddBone {
        parent: new.parent,
        place,
        name: tr("Bone").to_owned(),
        skeleton: tr("Skeleton").to_owned(),
    };
    ctx.commands.run(tr("Add a bone"), bone);
}

/// The point of the world under the mouse, as far from the eye as another one.
///
/// # Arguments
///
/// * `projection` - where the points of the world are on the screen
/// * `pointer` - the mouse
/// * `other` - what gives the distance
/// * `step` - puts it on a grid with this size, in meters
fn place_at(projection: &Projection, pointer: Pos2, other: Vec3, step: Option<f32>) -> Vec3 {
    let ray = projection.ray(pointer);
    let depth = -projection.eye().to_eye().transform_point3(other).z;
    let place = ray.origin + ray.direction * depth.max(ray.start);
    step.map_or(place, |step| (place / step).round() * step)
}

/// Draws the bone that is not there yet.
///
/// # Arguments
///
/// * `ui` - what draws it
/// * `ctx` - where the view is
/// * `new` - what the user started
/// * `place` - where the mouse puts it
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
