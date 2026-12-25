use engine_api::ecs::{
    Access, Changed, ChildOf, Entity, FnSystem, Query, SystemContext, With, Without,
};
use glam::Affine3A;
use scene_types::{GlobalTransform, Transform};

/// The system that computes where everything is in the world, from the places relative
/// to the parents.
pub fn system() -> FnSystem<impl FnMut(&mut SystemContext<'_>) + use<>> {
    let access = Access::new()
        .query::<(Entity, &Transform, Option<&ChildOf>)>()
        .query::<(Entity, With<GlobalTransform>, Without<Transform>)>()
        .query::<Changes>()
        .query::<&mut GlobalTransform>();
    FnSystem::new("scene.transforms", access, |ctx| {
        propagate(ctx);
        remove_outdated(ctx);
    })
}

/// Where to go down from, and the place of what is above.
type Start = (Entity, Affine3A);

/// What tells that an entity has to move.
type Changes = (
    Entity,
    With<Transform>,
    Option<Changed<Transform>>,
    Option<Changed<ChildOf>>,
    Option<Changed<GlobalTransform>>,
);

/// Only computes the places that may be different from those of the last run. When a
/// component is gone somewhere, all of them are computed again, because an entity that
/// lost something does not count as changed.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn propagate(ctx: &mut SystemContext<'_>) {
    let is_lost = ctx.lost::<Transform>() || ctx.lost::<ChildOf>() || ctx.lost::<GlobalTransform>();
    let starts = match is_lost {
        true => None,
        false => changed(ctx),
    };
    let starts = starts.unwrap_or_else(|| roots(ctx));
    go_down(ctx, starts);
}

/// Each entity that does not follow another one. A parent without any place does not move
/// its children.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn roots(ctx: &SystemContext<'_>) -> Vec<Start> {
    let transforms = ctx.query::<(Entity, &Transform, Option<&ChildOf>)>();
    let roots = transforms.iter().filter(|(_, _, parent)| {
        let parent = parent.and_then(|parent| transforms.get(parent.0));
        parent.is_none()
    });
    roots
        .map(|(entity, ..)| (entity, Affine3A::IDENTITY))
        .collect()
}

/// Each entity that changed, without those that follow another one that did. `None` if
/// the place of a parent is not known. A parent without a transform does not count.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn changed(ctx: &SystemContext<'_>) -> Option<Vec<Start>> {
    let changes = ctx.query::<Changes>();
    let places = ctx.query::<&GlobalTransform>();
    let parents = ctx.query::<(&ChildOf, With<Transform>)>();
    let parent = |entity| {
        let parent = parents.get(entity).map(|(link, ())| link.0);
        parent.filter(|parent| changes.get(*parent).is_some())
    };
    let is_changed = |entity| changes.get(entity).is_some_and(has_changed);
    let mut starts = Vec::new();
    for (entity, ..) in changes.iter().filter(|it| has_changed(*it)) {
        let parent_of_it = parent(entity);
        let mut above = parent_of_it;
        while let Some(entity) = above.filter(|entity| !is_changed(*entity)) {
            above = parent(entity);
        }
        if above.is_none() {
            let place = match parent_of_it {
                Some(parent) => places.get(parent)?.affine,
                None => Affine3A::IDENTITY,
            };
            starts.push((entity, place));
        }
    }
    Some(starts)
}

/// Whether one of the components that matter changed.
///
/// # Arguments
///
/// * `transform` - There if the transform changed.
/// * `parent` - There if the parent changed.
/// * `place` - There if the place in the world changed.
fn has_changed(
    (_, (), transform, parent, place): (Entity, (), Option<()>, Option<()>, Option<()>),
) -> bool {
    transform.or(parent).or(place).is_some()
}

/// Computes the places of some entities, and of everything below them. A child whose
/// relation is disabled is on its own.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
/// * `starts` - The entities, each with the place of its parent.
fn go_down(ctx: &mut SystemContext<'_>, starts: Vec<Start>) {
    let mut missing = Vec::new();
    let transforms = ctx.query::<(Entity, &Transform, Option<&ChildOf>)>();
    let mut globals = ctx.query::<&mut GlobalTransform>();
    let mut waiting = starts;
    while let Some((entity, above)) = waiting.pop() {
        let Some((_, transform, _)) = transforms.get(entity) else {
            continue;
        };
        let affine = above * transform.affine();
        if !store(&mut globals, entity, affine) {
            missing.push((entity, GlobalTransform { affine }));
        }
        for &child in ctx.sources::<ChildOf>(entity) {
            if let Some((_, _, Some(_))) = transforms.get(child) {
                waiting.push((child, affine));
            }
        }
    }
    drop((transforms, globals));
    let mut deferred = ctx.deferred();
    for (entity, global) in missing {
        deferred.insert(entity, global);
    }
}

/// Changes the place of an entity, which only counts as changed if it did. Returns
/// whether the entity has one.
///
/// # Arguments
///
/// * `globals` - The places.
/// * `entity` - The entity.
/// * `affine` - The new place.
fn store(globals: &mut Query<'_, &mut GlobalTransform>, entity: Entity, affine: Affine3A) -> bool {
    let global = globals.get_mut(entity);
    let is_there = global.is_some();
    if let Some(mut global) = global {
        global.set_if_neq(GlobalTransform { affine });
    }
    is_there
}

/// An entity that lost its transform is not anywhere anymore.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn remove_outdated(ctx: &mut SystemContext<'_>) {
    let outdated = ctx.query::<(Entity, With<GlobalTransform>, Without<Transform>)>();
    let outdated: Vec<_> = outdated.iter().map(|(entity, ..)| entity).collect();
    let mut deferred = ctx.deferred();
    for entity in outdated {
        deferred.remove::<GlobalTransform>(entity);
    }
}
