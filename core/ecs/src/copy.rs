//! Copies of entities.

use crate::component::Component;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::prefab::PrefabInstance;
use crate::world::World;
use std::collections::{HashMap, HashSet};

/// Entities to copy, with the copy of each.
type Copies = HashMap<Entity, Entity>;

impl World {
    /// Copies entities along with those that depend on them, such as their children.
    /// Returns the copies of the given ones, in the same order.
    ///
    /// Links between copied entities lead to the copies, and other links stay the same.
    /// What is not saved is not copied: such fields get their default value. A part of a prefab copied
    /// without the root of its instance does not follow the prefab. Nothing changes on
    /// error.
    pub fn copy(&mut self, entities: &[Entity]) -> Result<Vec<Entity>, EcsError> {
        if let Some(dead) = entities.iter().find(|entity| !self.is_alive(**entity)) {
            return Err(EcsError::DeadEntity(*dead));
        }
        // From the top, so that the copies are created in the same order.
        let mut seen = HashSet::new();
        let mut originals = Vec::new();
        for entity in entities {
            let below = self.dependents(*entity).into_iter().rev();
            let tree = std::iter::once(*entity).chain(below);
            originals.extend(tree.filter(|entity| seen.insert(*entity)));
        }
        let mut copies = Copies::new();
        for original in &originals {
            copies.insert(*original, self.spawn(())?);
        }
        let filled = originals
            .iter()
            .try_for_each(|original| self.fill_copy(*original, &copies));
        if let Err(error) = filled {
            for copy in copies.values() {
                self.despawn(*copy);
            }
            return Err(error);
        }
        Ok(entities.iter().map(|entity| copies[entity]).collect())
    }

    fn fill_copy(&mut self, original: Entity, copies: &Copies) -> Result<(), EcsError> {
        let copy = copies[&original];
        let same_or_copy = |entity| copies.get(&entity).copied().unwrap_or(entity);
        for id in self.lasting_ids(original) {
            if id == PrefabInstance::ID && !self.is_whole_instance(original, copies) {
                continue;
            }
            let Some(saved) = self.save_component(original, id).transpose()? else {
                continue;
            };
            let value = self.convert(id, saved.value, saved.version, &same_or_copy)?;
            self.insert_value(copy, id, value.value)?;
            self.set_enabled_by_id(copy, id, saved.enabled);
        }
        Ok(())
    }

    fn is_whole_instance(&self, part: Entity, copies: &Copies) -> bool {
        let instance = self.get::<PrefabInstance>(part);
        instance.is_some_and(|instance| copies.contains_key(&instance.root))
    }
}
