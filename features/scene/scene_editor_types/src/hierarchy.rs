use editor_api::WorldView;
use engine_api::ecs::{ChildOf, Entity};
use std::collections::HashSet;

/// Leaves out the entities that go along with another one, being below it.
pub fn without_children(world: WorldView, entities: &[Entity]) -> Vec<Entity> {
    let all: HashSet<_> = entities.iter().copied().collect();
    let is_below = |entity: &Entity| ancestors(world, *entity).any(|it| all.contains(&it));
    let tops = entities.iter().filter(|entity| !is_below(entity));
    tops.copied().collect()
}

/// The parent of an entity, then the parent of the parent, and so on.
pub fn ancestors(world: WorldView, entity: Entity) -> impl Iterator<Item = Entity> {
    std::iter::successors(parent_of(world, entity), move |it| parent_of(world, *it))
}

pub fn parent_of(world: WorldView, entity: Entity) -> Option<Entity> {
    world.get::<ChildOf>(entity).map(|link| link.0)
}
