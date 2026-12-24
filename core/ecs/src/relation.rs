//! Components that link an entity to another one.

use crate::Component;
use crate::entity::Entity;
use bevy_reflect::Reflect;
use std::collections::{HashMap, HashSet};

/// Component that points to another entity, such as the parent of a child.
///
/// Implement it with `#[component(id = "...", relation = "despawn")]` or
/// `relation = "detach"`, which tells what happens when the target dies. The first
/// field is the target, and there can be others.
///
/// The world knows the sources of each target, see
/// [`World::sources`](crate::World::sources). To keep them right, a relation cannot
/// be edited in place: insert it again to change it.
pub trait Relation: Component {
    fn target(&self) -> Entity;
}

/// What happens to the source of a relation when its target dies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnTargetDespawn {
    /// It dies too. An entity cannot depend on itself, even through others.
    Despawn,
    /// It only loses the relation.
    Detach,
}

/// Rule of a relation, part of its [`Component`] implementation.
pub struct RelationRule<T> {
    pub on_target_despawn: OnTargetDespawn,
    pub target: fn(&T) -> Entity,
}

/// Parent of an entity in the scene hierarchy. Children die with their parent.
#[derive(Component, Reflect, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[component(id = "engine.child_of", relation = "despawn")]
pub struct ChildOf(pub Entity);

/// Links of one relation, readable from both ends.
#[derive(Default)]
pub(crate) struct Links {
    targets: HashMap<Entity, Entity>,
    /// Sources of each target, oldest link first. Never holds an empty list.
    sources: HashMap<Entity, Vec<Entity>>,
}

impl Links {
    pub fn sources(&self, target: Entity) -> &[Entity] {
        self.sources.get(&target).map_or(&[], Vec::as_slice)
    }

    /// Changes the target of `source`. It keeps its place if the target is the same.
    pub fn link(&mut self, source: Entity, target: Entity) {
        if self.targets.get(&source) == Some(&target) {
            return;
        }
        self.unlink(source);
        self.targets.insert(source, target);
        self.sources.entry(target).or_default().push(source);
    }

    pub fn unlink(&mut self, source: Entity) {
        let Some(target) = self.targets.remove(&source) else {
            return;
        };
        let Some(sources) = self.sources.get_mut(&target) else {
            return;
        };
        // The latest ones are the most likely to go.
        if let Some(position) = sources.iter().rposition(|other| *other == source) {
            sources.remove(position);
        }
        if sources.is_empty() {
            self.sources.remove(&target);
        }
    }

    /// Whether `source` can be reached from `entity` by going from target to target.
    pub fn leads_to(&self, entity: Entity, source: Entity) -> bool {
        // Only asked for relations without cycles, so this ends.
        let mut path =
            std::iter::successors(Some(entity), |entity| self.targets.get(entity).copied());
        path.any(|entity| entity == source)
    }

    /// Every source. Those of a same target are in order.
    pub fn into_sources(self) -> impl Iterator<Item = Entity> {
        self.sources.into_values().flatten()
    }

    pub fn memory_bytes(&self) -> usize {
        let lists = self.sources.values();
        let listed: usize = lists.map(Vec::capacity).sum();
        listed * size_of::<Entity>()
            + self.targets.capacity() * size_of::<(Entity, Entity)>()
            + self.sources.capacity() * size_of::<(Entity, Vec<Entity>)>()
    }
}

/// Entities that die with `root`, without itself. Each one comes after the entity
/// it depends on. `sources` lists those that depend directly on an entity.
pub(crate) fn dependents<'a>(
    root: Entity,
    sources: impl Fn(Entity) -> Vec<&'a [Entity]>,
) -> Vec<Entity> {
    let mut found = vec![root];
    // Several relations together can form a cycle.
    let mut seen = HashSet::from([root]);
    let mut next = 0;
    while let Some(entity) = found.get(next) {
        for source in sources(*entity).into_iter().flatten() {
            if seen.insert(*source) {
                found.push(*source);
            }
        }
        next += 1;
    }
    found.remove(0);
    found
}
