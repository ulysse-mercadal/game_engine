use crate::targets::several_with_mesh;
use crate::{line, provide, shortcut};
use bevy_reflect::Reflect;
use edit_mesh_types::Domain;
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity};
use engine_api::{CommandError, DespawnAll, SetComponent};
use modeling_editor_types::{InSteps, ModifierBinding, RightClick, Steps, ancestors, menus};
use vertex_points_types::VertexPoint;

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<Join>::new("Join"));
    let line = line("Join", &menus::OBJECT, Join::default());
    let line = line.at(22).at_right_click(RightClick::new(34));
    provide(
        registrar,
        [line.shortcut(shortcut(Modifiers::COMMAND, Key::J))],
    );
}

/// Puts the meshes of several objects in the last one, and removes the others. The meshes stay where
/// they are in the world, and those without a mesh are left alone. What is below the objects that
/// leave goes below the last one. Their modifiers are lost. If other objects have the same mesh as
/// the last one, it gets its own.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.join")]
pub struct Join {
    /// Those to join, or the selected ones if there is none. The last one stays.
    pub objects: Vec<Entity>,
}

impl Action for Join {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        several_with_mesh(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let mut objects = several_with_mesh(ctx, &self.objects)?;
        let Some(last) = objects.pop() else {
            return Ok(());
        };
        let bindings = ModifierBinding::all(ctx.extensions);
        let change = InSteps {
            objects: vec![last],
            change: move |steps: &mut Steps| join(steps, &objects, last, &bindings),
        };
        ctx.commands.run(tr("Join"), change);
        Ok(())
    }
}

/// Puts the meshes of objects in another one.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `objects` - Those that leave.
/// * `last` - The one that stays.
/// * `bindings` - How modifiers remember other objects.
fn join(
    steps: &mut Steps,
    objects: &[Entity],
    last: Entity,
    bindings: &[ModifierBinding],
) -> Result<(), CommandError> {
    move_points(steps, objects, last)?;
    let old_place = steps.place(last);
    empty(steps, objects, last)?;
    let place = steps.place(last);
    let to_last = place.inverse();
    if !to_last.is_finite() {
        return Err(CommandError::new("the object is flat"));
    }
    let stored = steps.own_mesh(last)?;
    let mut joined = match place == old_place {
        true => stored.mesh.as_ref().clone(),
        false => stored.mesh.placed(to_last * old_place),
    };
    if place != old_place {
        steps.move_bound(last, to_last * old_place, bindings)?;
    }
    for object in objects {
        let mesh = steps.mesh(*object)?.mesh;
        joined = joined.joined(&mesh, to_last * steps.place(*object));
    }
    steps.replace(&stored.path, joined)?;
    steps.run(DespawnAll(objects.to_vec())).map(drop)
}

/// Gives their new numbers to the vertices that points are on: those of each object come after the ones
/// before.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `objects` - Those that leave.
/// * `last` - The one that stays, whose vertices are the first ones.
fn move_points(steps: &mut Steps, objects: &[Entity], last: Entity) -> Result<(), CommandError> {
    let mut before = steps.mesh(last)?.mesh.count(Domain::Vertex) as u32;
    for object in objects {
        for child in steps.children(*object) {
            let point = steps
                .world
                .get::<VertexPoint>(child)
                .map(|point| point.clone());
            let Some(mut point) = point else {
                continue;
            };
            point
                .vertices
                .iter_mut()
                .for_each(|vertex| *vertex += before);
            steps.run(SetComponent::new(child, &point))?;
        }
        before += steps.mesh(*object)?.mesh.count(Domain::Vertex) as u32;
    }
    Ok(())
}

/// Takes what is below objects that leave, and puts it below the one that stays. This one goes out
/// first, as its place can change if it was slanted.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `objects` - Those that leave.
/// * `last` - The one that stays.
fn empty(steps: &mut Steps, objects: &[Entity], last: Entity) -> Result<(), CommandError> {
    let is_staying = |entity: &Entity| !objects.contains(entity);
    let above_last = std::iter::once(last).chain(ancestors(steps.world, last));
    let above_last: Vec<_> = above_last.collect();
    let parent = |entity: &Entity| ancestors(steps.world, *entity).next();
    let is_below_one = |entity: &Entity| parent(entity).is_some_and(|it| !is_staying(&it));
    let out = above_last.iter().copied();
    let out: Vec<_> = out
        .filter(|entity| is_staying(entity) && is_below_one(entity))
        .collect();
    for entity in out.into_iter().rev() {
        let parent = ancestors(steps.world, entity).find(is_staying);
        steps.move_below(entity, parent)?;
    }
    for object in objects {
        for child in steps.children(*object).into_iter().filter(is_staying) {
            steps.move_below(child, Some(last))?;
        }
    }
    Ok(())
}
