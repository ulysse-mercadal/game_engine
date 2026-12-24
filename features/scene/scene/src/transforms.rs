use engine_api::ecs::{Access, ChildOf, Entity, FnSystem, Query, SystemContext, With, Without};
use glam::Affine3A;
use scene_types::{GlobalTransform, Transform};

pub fn system() -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    let access = Access::new()
        .query::<(Entity, &Transform, Option<&ChildOf>)>()
        .query::<(Entity, With<GlobalTransform>, Without<Transform>)>()
        .query::<&mut GlobalTransform>();
    FnSystem::new("scene.transforms", access, |ctx| {
        propagate(ctx);
        remove_outdated(ctx);
    })
}

/// Goes down from each entity that does not follow another one.
fn propagate(ctx: &mut SystemContext<'_>) {
    let mut missing = Vec::new();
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
            if !store(&mut globals, entity, affine) {
                missing.push((entity, GlobalTransform { affine }));
            }
            for &child in ctx.sources::<ChildOf>(entity) {
                // Its relation can be disabled, in which case it is on its own.
                if let Some((_, transform, Some(_))) = transforms.get(child) {
                    waiting.push((child, affine * transform.affine()));
                }
            }
        }
    }
    drop((transforms, globals));
    let mut deferred = ctx.deferred();
    for (entity, global) in missing {
        deferred.insert(entity, global);
    }
}

/// Only marks the component as changed if it did. Returns whether the entity has one.
fn store(globals: &mut Query<'_, &mut GlobalTransform>, entity: Entity, affine: Affine3A) -> bool {
    let global = globals.get_mut(entity);
    let is_there = global.is_some();
    if let Some(mut global) = global {
        global.set_if_neq(GlobalTransform { affine });
    }
    is_there
}

/// An entity that lost its transform is not anywhere anymore.
fn remove_outdated(ctx: &mut SystemContext<'_>) {
    let outdated = ctx.query::<(Entity, With<GlobalTransform>, Without<Transform>)>();
    let outdated: Vec<_> = outdated.iter().map(|(entity, ..)| entity).collect();
    let mut deferred = ctx.deferred();
    for entity in outdated {
        deferred.remove::<GlobalTransform>(entity);
    }
}
