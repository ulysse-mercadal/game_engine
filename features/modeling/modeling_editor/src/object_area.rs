//! Selects the objects in a box or in a lasso.

use crate::area::{Area, Mode};
use crate::object_mode::shown_objects;
use crate::own_tool::OwnTool;
use crate::pick::Zone;
use crate::state::Modeling;
use editor_api::WorldView;
use editor_api::egui::{PointerButton, Pos2, Ui};
use engine_api::Assets;
use engine_api::ecs::Entity;
use scene_editor_types::{Projection, ToolContext};
use scene_types::{DrawnMeshes, GlobalTransform, Mesh, MeshInstance};

/// Starts an area when the user drags the left button, or moves the object that they drag if they hold the tool for it.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
pub fn start(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling) {
    let modifiers = ui.input(|input| input.modifiers);
    let is_dragged = ctx.view.drag_started_by(PointerButton::Primary);
    if !is_dragged || modifiers.alt || state.has_tool || state.cursor_button.is_some() {
        return;
    }
    let pressed = ui.input(|input| input.pointer.press_origin());
    let mode = ui.input(|input| Mode::of_box(input, state.effect));
    if state.own_tool == OwnTool::Grab
        && let Some(under) = pressed.and_then(|at| (ctx.pick)(at))
    {
        if !ctx.selection.contains(under) {
            let others = ctx.selection.entities().iter().copied();
            let others: Vec<_> = others.filter(|_| modifiers.shift).collect();
            ctx.selection.select_all(others.into_iter().chain([under]));
        }
        state.grabs = true;
        return;
    }
    state.area = Some(match state.own_tool {
        OwnTool::Lasso => Area::Lasso {
            line: pressed.into_iter().collect(),
            mode,
        },
        _ => Area::Box {
            start: pressed,
            mode,
        },
    });
}

/// Selects the objects that have a part in a zone.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
/// * `zone` - The zone.
/// * `mode` - What to do with them.
pub fn select(ctx: &mut ToolContext, zone: Zone, mode: Mode) {
    let world = ctx.world;
    let mut found = shown_objects(world, ctx.session);
    found.retain(|it| is_in(world, ctx.projection, *it, zone));
    let old = ctx.selection.entities().to_vec();
    let is_found = |it: &Entity| found.contains(it);
    let is_new = |it: &Entity| !old.contains(it);
    let new: Vec<_> = match mode {
        Mode::Replace => found,
        Mode::Remove => old.into_iter().filter(|it| !is_found(it)).collect(),
        Mode::Intersect => old.into_iter().filter(is_found).collect(),
        Mode::Add => {
            let added: Vec<_> = found.into_iter().filter(is_new).collect();
            old.into_iter().chain(added).collect()
        }
        Mode::Toggle => {
            let kept: Vec<_> = old.iter().copied().filter(|it| !is_found(it)).collect();
            let added: Vec<_> = found.iter().copied().filter(is_new).collect();
            kept.into_iter().chain(added).collect()
        }
    };
    ctx.selection.select_all(new);
}

/// Whether an edge of an object is in a zone. One that draws nothing is where its origin is.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `projection` - Where the points of the world are on the screen.
/// * `object` - The object.
/// * `zone` - The zone.
fn is_in(world: WorldView, projection: &Projection, object: Entity, zone: Zone) -> bool {
    let Some(place) = world.get::<GlobalTransform>(object) else {
        return false;
    };
    let assets = world.resource::<Assets>();
    let instance = world.get::<MeshInstance>(object);
    let computed = world.get::<DrawnMeshes>(object);
    let computed = computed.iter().flat_map(|meshes| &meshes.0);
    let drawn = instance.as_deref().into_iter().chain(computed);
    let assets = assets.as_deref();
    let meshes = drawn.filter_map(|it| assets?.get::<Mesh>(&it.mesh));
    let mut meshes = meshes.peekable();
    if meshes.peek().is_none() {
        let origin = projection.point(place.position());
        return origin.is_some_and(|origin| zone.contains(origin));
    }
    meshes.any(|mesh| {
        let points = mesh.vertices().iter().map(|vertex| {
            let point = place.affine.transform_point3(vertex.position.into());
            projection.point(point)
        });
        let points: Vec<Option<Pos2>> = points.collect();
        mesh.indices().chunks_exact(3).any(|corners| {
            let [a, b, c] = [0, 1, 2].map(|corner| points[corners[corner] as usize]);
            let sides = [a.zip(b), b.zip(c), c.zip(a)];
            let mut sides = sides.into_iter().flatten();
            sides.any(|(from, to)| zone.crosses([from, to]))
        })
    })
}
