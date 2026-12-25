use crate::steps::{InSteps, Steps};
use crate::{line, provide, shortcut};
use bevy_reflect::Reflect;
use editor_api::egui::{Key, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{ChildOf, Component, Entity, World};
use engine_api::{CommandError, DespawnAll};
use glam::Affine3A;
use modeling_editor_types::menus;

/// Adds the tool.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<Join>::new("Join"));
    let line = line("Join", &menus::OBJECT, Join::default());
    provide(
        registrar,
        [line.shortcut(shortcut(Modifiers::COMMAND, Key::J))],
    );
}

/// Puts the meshes of several objects in the last one, and removes the others. Nothing moves in the
/// world. What is below the objects that leave goes below the last one. Their modifiers are lost.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.join")]
pub struct Join {
    /// Those to join, or the selected ones if there is none. The last one stays.
    pub objects: Vec<Entity>,
}

impl Action for Join {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        match ctx.objects(&self.objects)?.len() {
            1 => Err(ActionError::new(tr("Select several objects first"))),
            _ => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let mut objects = ctx.objects(&self.objects)?;
        let Some(last) = objects.pop() else {
            return Ok(());
        };
        objects.retain(|object| *object != last);
        let change = InSteps {
            objects: vec![last],
            change: move |steps: &mut Steps| join(steps, &objects, last),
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
fn join(steps: &mut Steps, objects: &[Entity], last: Entity) -> Result<(), CommandError> {
    let place = steps.place(last);
    let new_place = empty(steps, objects, last)?;
    let to_last = new_place.inverse();
    if !to_last.is_finite() {
        return Err(CommandError::new("the object is flat"));
    }
    let stored = steps.mesh(last)?;
    let mut joined = match new_place == place {
        true => stored.mesh.as_ref().clone(),
        false => stored.mesh.placed(to_last * place),
    };
    for object in objects {
        let mesh = steps.mesh(*object)?.mesh;
        joined = joined.joined(&mesh, to_last * steps.place(*object));
    }
    steps.replace(&stored.path, joined)?;
    steps.run(DespawnAll(objects.to_vec())).map(drop)
}

/// Takes what is below objects that leave, and puts it below the one that stays. Returns where this
/// one is then: a place that is slanted by those above it cannot be kept without them.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `objects` - Those that leave.
/// * `last` - The one that stays.
fn empty(steps: &mut Steps, objects: &[Entity], last: Entity) -> Result<Affine3A, CommandError> {
    let mut place = steps.place(last);
    for object in objects {
        let is_staying = |child: &Entity| !objects.contains(child);
        for child in steps.children(*object).into_iter().filter(is_staying) {
            let is_above_last = std::iter::once(last)
                .chain(ancestors(steps.world, last))
                .any(|it| it == child);
            if !is_above_last {
                steps.move_below(child, Some(last))?;
                continue;
            }
            let parent = ancestors(steps.world, *object).find(|it| !objects.contains(it));
            let old = steps.place(child);
            let new = steps.move_below(child, parent)?;
            if new != old {
                place = new * old.inverse() * place;
            }
        }
    }
    Ok(place)
}

/// The objects above another one, the closest first.
///
/// # Arguments
///
/// * `world` - Where they are.
/// * `object` - The object.
fn ancestors(world: &World, object: Entity) -> impl Iterator<Item = Entity> {
    let parent = |object: Entity| world.get::<ChildOf>(object).map(|parent| parent.0);
    std::iter::successors(parent(object), move |object| parent(*object))
}
