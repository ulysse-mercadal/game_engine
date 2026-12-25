use engine_api::ecs::{ChildOf, Entity, World};
use glam::Affine3A;
use scene_types::{Previewed, Transform};

/// Where an entity really is from its parent, even while an animation shows it elsewhere.
///
/// # Arguments
///
/// * `world` - Where to look.
/// * `entity` - The one to look for.
pub fn real_transform(world: &World, entity: Entity) -> Affine3A {
    let Some(now) = world.get::<Transform>(entity) else {
        return Affine3A::IDENTITY;
    };
    let previewed = world.get::<Previewed>(entity);
    previewed
        .map_or(*now, |previewed| previewed.real_place(&now))
        .affine()
}

/// Where an entity really is in the world.
///
/// # Arguments
///
/// * `world` - Where to look.
/// * `entity` - The one to look for.
pub fn real_place(world: &World, entity: Entity) -> Affine3A {
    let mut place = real_transform(world, entity);
    let mut next = world.get::<ChildOf>(entity).map(|link| link.0);
    while let Some(parent) = next {
        place = real_transform(world, parent) * place;
        next = world.get::<ChildOf>(parent).map(|link| link.0);
    }
    place
}
