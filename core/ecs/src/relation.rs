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
/// be edited in place: insert it again to change it. A mutable query on a relation
/// passes `cargo check`, but does not build.
pub trait Relation: Component {
    /// The entity that this one aims at.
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
#[component(id = "engine.child_of", relation = "despawn", always_active)]
pub struct ChildOf(pub Entity);

/// Links of one relation, readable from both ends.
#[derive(Default)]
pub(crate) struct Links {
    targets: HashMap<Entity, Entity>,
    /// Sources of each target, oldest link first. Never holds an empty list.
    sources: HashMap<Entity, Vec<Entity>>,
}

impl Links {
    /// Entities that aim at a target, in the order they were linked.
    ///
    /// # Arguments
    ///
    /// * `target` - The entity that they aim at.
    pub fn sources(&self, target: Entity) -> &[Entity] {
        self.sources.get(&target).map_or(&[], Vec::as_slice)
    }

    /// Changes the target of an entity. It keeps its place if the target is the same.
    ///
    /// # Arguments
    ///
    /// * `source` - The entity that has the relation.
    /// * `target` - The entity that it aims at.
    pub fn link(&mut self, source: Entity, target: Entity) {
        if self.targets.get(&source) == Some(&target) {
            return;
        }
        self.unlink(source);
        self.targets.insert(source, target);
        self.sources.entry(target).or_default().push(source);
    }

    /// Removes the link of an entity, if it has one. The latest ones are the most
    /// likely to go, so the search starts from the end.
    ///
    /// # Arguments
    ///
    /// * `source` - The entity that has the relation.
    pub fn unlink(&mut self, source: Entity) {
        let Some(target) = self.targets.remove(&source) else {
            return;
        };
        let Some(sources) = self.sources.get_mut(&target) else {
            return;
        };
        if let Some(position) = sources.iter().rposition(|other| *other == source) {
            sources.remove(position);
        }
        if sources.is_empty() {
            self.sources.remove(&target);
        }
    }

    /// Whether a new link would close a cycle.
    ///
    /// Nothing leads to a new leaf, which is checked first to keep long chains fast to build.
    /// Only call it for relations without cycles, or it could never end.
    ///
    /// # Arguments
    ///
    /// * `source` - The entity that has the relation.
    /// * `target` - The entity that it aims at.
    pub fn would_loop(&self, source: Entity, target: Entity) -> bool {
        if self.sources(source).is_empty() {
            return source == target;
        }
        let mut path =
            std::iter::successors(Some(target), |entity| self.targets.get(entity).copied());
        path.any(|entity| entity == source)
    }

    /// One source of each cycle. Without their links, there are no cycles left.
    ///
    /// # Arguments
    ///
    /// * `sources` - The entities to start from.
    pub fn loops(&self, sources: &[Entity]) -> Vec<Entity> {
        let mut walks = HashMap::new();
        let numbered = sources.iter().enumerate();
        numbered
            .filter_map(|(walk, source)| self.find_loop(*source, walk, &mut walks))
            .collect()
    }

    /// Goes from target to target, up to an entity that a walk already went through. Returns
    /// this entity if it was the same walk, which means that it is in a cycle.
    ///
    /// # Arguments
    ///
    /// * `source` - Where to start.
    /// * `walk` - Number of this walk.
    /// * `walks` - The latest walk that went through each entity.
    fn find_loop(
        &self,
        source: Entity,
        walk: usize,
        walks: &mut HashMap<Entity, usize>,
    ) -> Option<Entity> {
        let mut entity = source;
        while let Some(target) = self.targets.get(&entity) {
            if let Some(earlier) = walks.insert(entity, walk) {
                return (earlier == walk).then_some(entity);
            }
            entity = *target;
        }
        None
    }

    /// Every source. Those of a same target are in order.
    pub fn into_sources(self) -> impl Iterator<Item = Entity> {
        self.sources.into_values().flatten()
    }

    /// Memory that the links take.
    pub fn memory_bytes(&self) -> usize {
        let lists = self.sources.values();
        let listed: usize = lists.map(Vec::capacity).sum();
        listed * size_of::<Entity>()
            + self.targets.capacity() * size_of::<(Entity, Entity)>()
            + self.sources.capacity() * size_of::<(Entity, Vec<Entity>)>()
    }
}

/// Entities that die with another one, without itself. Each one comes before those it
/// depends on. Several relations together can lead to the same entity twice, or loop, so
/// each one is only entered once.
///
/// # Arguments
///
/// * `root` - The entity that dies.
/// * `sources` - Calls its second argument with the entities that depend directly on the first one.
pub(crate) fn dependents(
    root: Entity,
    sources: impl Fn(Entity, &mut dyn FnMut(Entity)),
) -> Vec<Entity> {
    enum Step {
        Enter(Entity),
        Leave(Entity),
    }

    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut steps = vec![Step::Enter(root)];
    while let Some(step) = steps.pop() {
        match step {
            Step::Enter(entity) if seen.insert(entity) => {
                steps.push(Step::Leave(entity));
                sources(entity, &mut |source| steps.push(Step::Enter(source)));
            }
            Step::Enter(_) => {}
            Step::Leave(entity) => found.push(entity),
        }
    }
    found.pop();
    found
}
