use editor_api::WorldView;
use engine_api::ecs::{ChildOf, Entity};

/// The parent of an entity, then the parent of the parent, and so on.
pub fn ancestors(world: WorldView, entity: Entity) -> impl Iterator<Item = Entity> {
    std::iter::successors(parent_of(world, entity), move |it| parent_of(world, *it))
}

pub fn parent_of(world: WorldView, entity: Entity) -> Option<Entity> {
    world.get::<ChildOf>(entity).map(|link| link.0)
}
