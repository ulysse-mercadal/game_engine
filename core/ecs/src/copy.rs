//! Copies of entities.

use crate::component::Component;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::prefab::{PrefabInstance, SavedComponent};
use crate::world::World;
use std::collections::{HashMap, HashSet};

/// Entities to copy, with the copy of each.
type Copies = HashMap<Entity, Entity>;

/// Entities as they were at some point, with those that depended on them. They can be put in the world later, as often
/// as wanted, even once they are gone from it.
#[derive(Clone, Debug)]
pub struct CopiedEntities {
    /// Those that were asked for.
    asked: Vec<Entity>,
    /// All of them, from the top of each tree.
    all: Vec<Copied>,
}

/// An entity as it was.
#[derive(Clone, Debug)]
struct Copied {
    entity: Entity,
    components: Vec<(&'static str, SavedComponent)>,
}

impl CopiedEntities {
    /// Those that were asked for, in the same order.
    pub fn asked(&self) -> &[Entity] {
        &self.asked
    }

    /// All of them, with those that depended on them, from the top of each tree.
    pub fn all(&self) -> impl Iterator<Item = Entity> {
        self.all.iter().map(|copied| copied.entity)
    }
}

impl World {
    /// Copies entities along with those that depend on them, such as their children.
    /// Returns the copies of the given ones, in the same order.
    ///
    /// Links between copied entities lead to the copies, and other links stay the same.
    /// What is not saved is not copied: such fields get their default value. A part of a
    /// prefab copied without the root of its instance does not follow the prefab. Nothing
    /// changes on error.
    ///
    /// The copies are made from the top of each tree, so that they are in the same
    /// order.
    ///
    /// # Arguments
    ///
    /// * `entities` - The entities to copy.
    ///
    /// # Errors
    ///
    /// Fails if one of the entities is dead, or if a component cannot be copied.
    pub fn copy(&mut self, entities: &[Entity]) -> Result<Vec<Entity>, EcsError> {
        let copied = self.take_copy(entities)?;
        let copies = self.paste(&copied)?;
        Ok(entities.iter().map(|entity| copies[entity]).collect())
    }

    /// Reads entities along with those that depend on them, to [put them](Self::paste) in the world later.
    ///
    /// # Arguments
    ///
    /// * `entities` - The entities to copy.
    ///
    /// # Errors
    ///
    /// Fails if one of the entities is dead, or if a component cannot be saved.
    pub fn take_copy(&self, entities: &[Entity]) -> Result<CopiedEntities, EcsError> {
        if let Some(dead) = entities.iter().find(|entity| !self.is_alive(**entity)) {
            return Err(EcsError::DeadEntity(*dead));
        }
        let mut seen = HashSet::new();
        let mut all = Vec::new();
        for entity in entities {
            let below = self.dependents(*entity).into_iter().rev();
            let tree = std::iter::once(*entity).chain(below);
            all.extend(tree.filter(|entity| seen.insert(*entity)));
        }
        let all = all.into_iter().map(|entity| self.read(entity, &seen));
        Ok(CopiedEntities {
            asked: entities.to_vec(),
            all: all.collect::<Result<_, _>>()?,
        })
    }

    /// Reads the components of an entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `copied` - All those that are copied.
    fn read(&self, entity: Entity, copied: &HashSet<Entity>) -> Result<Copied, EcsError> {
        let ids = self.lasting_ids(entity).into_iter();
        let ids = ids.filter(|id| *id != PrefabInstance::ID || self.is_whole(entity, copied));
        let components = ids.filter_map(|id| {
            let saved = self.save_component(entity, id)?;
            Some(saved.map(|saved| (id, saved)))
        });
        Ok(Copied {
            entity,
            components: components.collect::<Result<_, _>>()?,
        })
    }

    /// Makes new entities as others were. Returns the new one for each of them.
    ///
    /// Links between them lead to the new ones. The other links stay the same, except those that need an entity that is
    /// gone since: they are left out. Nothing changes on error.
    ///
    /// # Arguments
    ///
    /// * `copied` - How they were.
    ///
    /// # Errors
    ///
    /// Fails if a component cannot be put back.
    pub fn paste(&mut self, copied: &CopiedEntities) -> Result<HashMap<Entity, Entity>, EcsError> {
        let new = self.spawn_in_order(copied.all.len());
        let copies: Copies = copied.all().zip(new).collect();
        let mut all = copied.all.iter();
        if let Err(error) = all.try_for_each(|copied| self.fill_copy(copied, &copies)) {
            for copy in copies.values() {
                self.despawn(*copy);
            }
            return Err(error);
        }
        Ok(copies)
    }

    /// Gives its components to the copy of an entity.
    ///
    /// # Arguments
    ///
    /// * `copied` - The entity, as it was.
    /// * `copies` - The copy of each entity that is copied.
    fn fill_copy(&mut self, copied: &Copied, copies: &Copies) -> Result<(), EcsError> {
        let copy = copies[&copied.entity];
        let same_or_copy = |entity| copies.get(&entity).copied().unwrap_or(entity);
        for (id, saved) in &copied.components {
            let value = self.convert(id, saved.value.clone(), saved.version, &same_or_copy)?;
            if value.target.is_some_and(|target| !self.is_alive(target)) {
                continue;
            }
            self.insert_value(copy, id, value.value)?;
            self.set_enabled_by_id(copy, id, saved.enabled);
        }
        Ok(())
    }

    /// Whether the root of the instance that an entity belongs to is copied too.
    ///
    /// # Arguments
    ///
    /// * `part` - An entity of the instance.
    /// * `copied` - All those that are copied.
    fn is_whole(&self, part: Entity, copied: &HashSet<Entity>) -> bool {
        let instance = self.get::<PrefabInstance>(part);
        instance.is_some_and(|instance| copied.contains(&instance.root))
    }
}
