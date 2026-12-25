//! Keeps a world aside, to come back to it.

use crate::entity::Entity;
use crate::error::EcsError;
use crate::prefab::{Prefab, SavedComponent};
use crate::world::{Host, World};
use std::collections::BTreeMap;

/// Callbacks can add entities each time others are removed. Past this many rounds, they are
/// not listened to anymore.
const MAX_ROUNDS: usize = 8;

/// Every entity of a world, as they were at some moment.
pub struct Snapshot {
    entities: Vec<Entity>,
    /// Relations come last, once their targets are complete.
    parts: Vec<Part>,
    prefabs: BTreeMap<String, Prefab>,
}

struct Part {
    entity: Entity,
    component: String,
    saved: SavedComponent,
}

impl Snapshot {
    /// Copies every entity and prefab of a world.
    ///
    /// Relations are saved by target, in the order of its links, so that children keep
    /// the one they have.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    pub(crate) fn take(world: &mut World) -> Result<Self, EcsError> {
        let entities: Vec<_> = world.entities().collect();
        let mut parts = Vec::new();
        for entity in &entities {
            for id in world.component_ids(*entity) {
                if world.descriptor(id)?.relation.is_none() {
                    parts.extend(world.save_part(*entity, id)?);
                }
            }
        }
        for target in &entities {
            for (source, id) in world.relations_to(*target) {
                parts.extend(world.save_part(source, id)?);
            }
        }
        for entity in &entities {
            world.keep_handle(*entity);
        }
        Ok(Self {
            entities,
            parts,
            prefabs: world.prefabs.clone(),
        })
    }

    /// Returns what could not be brought back.
    ///
    /// # Arguments
    ///
    /// * `world` - The world, whose entities are replaced.
    pub(crate) fn put_back(self, world: &mut World) -> Vec<EcsError> {
        world.despawn_all();
        world.prefabs = self.prefabs;
        world.follow_renamed_components();
        let mut errors = Vec::new();
        for entity in self.entities {
            errors.extend(world.restore(entity).err());
        }
        for part in self.parts {
            let result = world.restore_component(part.entity, &part.component, part.saved);
            errors.extend(result.err());
        }
        world.forget_changes();
        errors
    }
}

impl World {
    /// Copies a component. `None` if the entity does not have it.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `id` - Id of the component.
    fn save_part(&self, entity: Entity, id: &str) -> Result<Option<Part>, EcsError> {
        let saved = self.save_component(entity, id).transpose()?;
        Ok(saved.map(|saved| Part {
            entity,
            component: id.to_owned(),
            saved,
        }))
    }

    /// Prefabs name their components, and a plugin may have been compiled again since they were
    /// kept.
    fn follow_renamed_components(&mut self) {
        let renamed = self.components.renamed();
        for prefab in self.prefabs.values_mut() {
            prefab.rename_components(&renamed);
        }
    }

    /// Leaves nothing behind, not even what callbacks do when an entity is removed.
    fn despawn_all(&mut self) {
        for _ in 0..MAX_ROUNDS {
            self.flush();
            if self.entity_count() == 0 {
                break;
            }
            self.despawn_each();
        }
        self.despawn_each();
        self.forget_changes();
    }

    fn despawn_each(&mut self) {
        for entity in self.entities().collect::<Vec<_>>() {
            self.despawn(entity);
        }
    }
}
