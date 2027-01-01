//! The point that the user places in the scene, and what goes on it.

use crate::state::Modeling;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, tr};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, WorldView,
};
use engine_api::ecs::{Component, Entity};
use glam::{Affine3A, Quat, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{Cursor, MenuAction, MenuActions, WorkOn, active_place, menus};
use scene_editor_types::{ToolSettings, ancestors, place_objects};
use scene_types::{GlobalTransform, Transform};
use serde_json::json;
use std::collections::HashMap;

/// Puts the cursor back at the center of the world.
const TO_CENTER: KeyboardShortcut = KeyboardShortcut::new(Modifiers::SHIFT, Key::C);

/// Adds the actions and their lines in the menus.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let point = FieldLook::new("point", "Place").unit("m").decimals(3);
    let normal = FieldLook::new("normal", "Normal").decimals(3);
    let look = ActionLook::<PlaceCursor>::new("Place the cursor");
    registrar.action(look.field(point).field(normal));
    registrar.action(ActionLook::<SnapObjects>::new("Snap objects"));
    let objects = [
        ("Selection to the cursor", SnapTo::Cursor, false),
        ("Selection to the cursor, together", SnapTo::Cursor, true),
        ("Selection to the active one", SnapTo::Active, false),
        ("Selection to the grid", SnapTo::Grid, false),
    ];
    for (label, to, is_together) in objects {
        let action = SnapObjects {
            to,
            is_together,
            ..SnapObjects::default()
        };
        let line = MenuAction::new(label, &menus::ALIGN_OBJECTS, action).at(10);
        registrar.provide::<MenuActions>(Box::new(line.only_on(WorkOn::Objects)));
    }
    let places = [
        ("Cursor to the selection", CursorPlace::Selection),
        ("Cursor to the active one", CursorPlace::Active),
        ("Cursor to the grid", CursorPlace::Grid),
        ("Cursor to the center of the world", CursorPlace::Origin),
    ];
    for (label, to) in places {
        let action = PlaceCursor {
            to,
            ..PlaceCursor::default()
        };
        let menus = [
            (&menus::CURSOR, WorkOn::Mesh),
            (&menus::CURSOR_OF_OBJECTS, WorkOn::Objects),
        ];
        for (menu, work_on) in menus {
            let line = MenuAction::new(label, menu, action.clone()).icon(Icon::Gizmo);
            let line = match to {
                CursorPlace::Origin => line.shortcut(TO_CENTER),
                _ => line,
            };
            registrar.provide::<MenuActions>(Box::new(line.only_on(work_on)));
        }
    }
}

/// Where the cursor goes.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum CursorPlace {
    /// At the point of the settings.
    #[default]
    Point,
    /// In the middle of what is selected: the objects, or the parts of the mesh that is edited.
    Selection,
    /// On the last thing that was selected.
    Active,
    /// On the closest point of the grid that the view follows.
    Grid,
    /// At the center of the world.
    Origin,
}

/// Puts the 3D cursor of the modeling workspace somewhere. Operations can work from it, such as a turn
/// around it. It is only a mark: nothing of the scene changes, and this is not undone. The answer has
/// its place.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modeling.place_cursor")]
pub struct PlaceCursor {
    /// Where it goes.
    pub to: CursorPlace,
    /// The point of the world, when it is given.
    pub point: Vec3,
    /// Where the surface at this point looks, for the Y axis of the cursor. The cursor follows the axes of the world
    /// without it.
    pub normal: Vec3,
}

impl Action for PlaceCursor {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match self.to {
            CursorPlace::Selection | CursorPlace::Active => place_of(ctx, self.to).map(drop),
            _ => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let place = match self.to {
            CursorPlace::Point => self.point,
            CursorPlace::Origin => Vec3::ZERO,
            CursorPlace::Grid => {
                let place = ctx.session.get_or_default::<Cursor>().place;
                on_grid(place, grid_step(ctx))
            }
            CursorPlace::Selection | CursorPlace::Active => place_of(ctx, self.to)?,
        };
        if !place.is_finite() {
            return Err(ActionError::new(tr("The place is not a number")));
        }
        let turn = match self.to {
            CursorPlace::Point => {
                let up = self.normal.try_normalize();
                up.map_or(Quat::IDENTITY, |up| Quat::from_rotation_arc(Vec3::Y, up))
            }
            CursorPlace::Origin => Quat::IDENTITY,
            _ => ctx.session.get_or_default::<Cursor>().turn,
        };
        ctx.session.insert(Cursor { place, turn });
        ctx.answer = json!({ "place": place });
        Ok(())
    }
}

/// Where what is selected is, in the world.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `to` - The last selected thing, or else the middle of all of them.
fn place_of(ctx: &ActionContext, to: CursorPlace) -> Result<Vec3, ActionError> {
    let main = ctx.object(None)?;
    let state = ctx.session.get::<Modeling>();
    let edited = state.and_then(|state| Some((state.edited(ctx.world, Some(main))?, state)));
    let Some((edited, state)) = edited else {
        let objects = match to {
            CursorPlace::Active => vec![main],
            _ => ctx.objects(&[])?,
        };
        return center_of(ctx.world, &objects).ok_or_else(no_place);
    };
    let mesh = &edited.mesh;
    let selection = Selection::of(mesh);
    let place = match to {
        CursorPlace::Active => active_place(mesh, state.selects),
        _ => (!selection.is_empty()).then(|| selection.center(mesh)),
    };
    let place = place.ok_or_else(|| ActionError::new(tr("Select something in the mesh first")))?;
    Ok(edited.place.transform_point3(place))
}

/// The point between objects. `None` if none of them has a place.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `objects` - The objects.
fn center_of(world: WorldView, objects: &[Entity]) -> Option<Vec3> {
    let places = objects.iter();
    let places = places.filter_map(|it| Some(world.get::<GlobalTransform>(*it)?.position()));
    let places: Vec<_> = places.collect();
    let count = places.len();
    (count > 0).then(|| places.iter().sum::<Vec3>() / count as f32)
}

/// Tells that what is selected is nowhere in the scene.
fn no_place() -> ActionError {
    ActionError::new(tr("The object has no place"))
}

/// The closest point of a grid.
///
/// # Arguments
///
/// * `place` - The point.
/// * `step` - Between two lines of the grid.
fn on_grid(place: Vec3, step: f32) -> Vec3 {
    match step > 0.0 {
        true => (place / step).round() * step,
        false => place,
    }
}

/// Between two lines of the grid that the view follows, in meters.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
fn grid_step(ctx: &ActionContext) -> f32 {
    let settings = ctx.session.get::<ToolSettings>().cloned();
    settings.unwrap_or_default().snap.distance
}

/// Where objects go.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum SnapTo {
    /// On the 3D cursor, that `modeling.place_cursor` moves.
    #[default]
    Cursor,
    /// On the last one of them.
    Active,
    /// On the closest point of the grid that the view follows, each one its own.
    Grid,
}

/// Moves objects onto the 3D cursor, the last selected one or the grid.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modeling.snap_objects")]
pub struct SnapObjects {
    /// Those to move, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// Where they go.
    pub to: SnapTo,
    /// Moves them all by the same distance, for their middle to be there.
    pub is_together: bool,
}

impl Action for SnapObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        let step = grid_step(ctx);
        let last = &objects[objects.len() - 1..];
        let point = match self.to {
            SnapTo::Active => center_of(ctx.world, last).ok_or_else(no_place)?,
            _ => ctx.session.get_or_default::<Cursor>().place,
        };
        let target = |place: Vec3| match self.to {
            SnapTo::Grid => on_grid(place, step),
            _ => point,
        };
        let center = center_of(ctx.world, &objects).ok_or_else(no_place)?;
        let together = target(center) - center;
        let wanted = objects.iter().filter_map(|object| {
            let place = center_of(ctx.world, &[*object])?;
            let wanted = match self.is_together {
                true => place + together,
                false => target(place),
            };
            Some((*object, wanted))
        });
        let places = moved_to(ctx.world, wanted.collect());
        if let Some(changes) = place_objects(ctx.world, places) {
            ctx.commands.run(tr("Snap objects"), changes);
        }
        Ok(())
    }
}

/// The places of objects from their parents, for them to be at some points of the world. The parents
/// can be among them.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `wanted` - The objects, with the point where each one goes.
fn moved_to(world: WorldView, mut wanted: Vec<(Entity, Vec3)>) -> HashMap<Entity, Transform> {
    wanted.sort_by_cached_key(|(object, _)| ancestors(world, *object).count());
    let mut moved = HashMap::new();
    for (object, point) in wanted {
        let mut above = ancestors(world, object);
        let is_carried = above.any(|parent| moved.contains_key(&parent));
        let is_there = center_of(world, &[object]) == Some(point);
        let Some(transform) = world
            .get::<Transform>(object)
            .filter(|_| is_carried || !is_there)
        else {
            continue;
        };
        let translation = parent_place(world, object, &moved).inverse();
        let translation = translation.transform_point3(point);
        if translation.is_finite() {
            let transform = Transform {
                translation,
                ..*transform
            };
            moved.insert(object, transform);
        }
    }
    moved
}

/// Where the parent of an object is once some others moved.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `object` - The object.
/// * `moved` - The new places of those that moved, from their parents.
fn parent_place(world: WorldView, object: Entity, moved: &HashMap<Entity, Transform>) -> Affine3A {
    let places = ancestors(world, object).map_while(|parent| {
        let known = moved.get(&parent).copied();
        known.or_else(|| world.get::<Transform>(parent).map(|it| *it))
    });
    places.fold(Affine3A::IDENTITY, |place, parent| parent.affine() * place)
}
