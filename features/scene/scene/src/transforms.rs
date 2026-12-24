use engine_api::ecs::{Access, ChildOf, Deferred, Entity, FnSystem, Query, SystemContext, World};
use glam::Affine3A;
use scene_types::{GlobalTransform, Transform};

/// Gives a [`GlobalTransform`] to an entity that just got a transform.
pub fn add_global(world: &World, entity: Entity, deferred: &mut Deferred<'_>) {
    if !world.has::<GlobalTransform>(entity) {
        let affine = world.get::<Transform>(entity).map(|it| it.affine());
        let affine = affine.unwrap_or_default();
        deferred.insert(entity, GlobalTransform { affine });
    }
}

pub fn system() -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    let access = Access::new()
        .query::<(Entity, &Transform, Option<&ChildOf>)>()
        .query::<&mut GlobalTransform>();
    FnSystem::new("scene.transforms", access, propagate)
}

/// Goes down from each entity that does not follow another one.
fn propagate(ctx: &mut SystemContext<'_>) {
    let transforms = ctx.query::<(Entity, &Transform, Option<&ChildOf>)>();
    let mut globals = ctx.query::<&mut GlobalTransform>();
    let mut waiting = Vec::new();
    for (entity, transform, parent) in transforms.iter() {
        // A parent without any place does not move its children.
        if parent.is_some_and(|parent| transforms.get(parent.0).is_some()) {
            continue;
        }
        waiting.push((entity, transform.affine()));
        while let Some((entity, affine)) = waiting.pop() {
            store(&mut globals, entity, affine);
            for &child in ctx.sources::<ChildOf>(entity) {
                // Its relation can be disabled, in which case it is on its own.
                if let Some((_, transform, Some(_))) = transforms.get(child) {
                    waiting.push((child, affine * transform.affine()));
                }
            }
        }
    }
}

/// Only marks the component as changed if it did.
fn store(globals: &mut Query<'_, &mut GlobalTransform>, entity: Entity, affine: Affine3A) {
    if let Some(mut global) = globals.get_mut(entity) {
        global.set_if_neq(GlobalTransform { affine });
    }
}
