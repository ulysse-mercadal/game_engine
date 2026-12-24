//! Keeps a world aside, to come back to it.

use crate::entity::Entity;
use crate::error::EcsError;
use crate::prefab::{Prefab, SavedComponent};
use crate::world::World;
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

impl World {
    /// Copies every entity and prefab, to come back to them with [`World::go_back`].
    ///
    /// Resources are not copied. Fields that are not saved get their default value.
    pub fn snapshot(&mut self) -> Result<Snapshot, EcsError> {
        let entities: Vec<_> = self.entities().collect();
        let mut parts = Vec::new();
        for entity in &entities {
            for id in self.component_ids(*entity) {
                if self.descriptor(id)?.relation.is_none() {
                    parts.extend(self.save_part(*entity, id)?);
                }
            }
        }
        for target in &entities {
            // In this order, children keep the one they have.
            for (source, id) in self.relations_to(*target) {
                parts.extend(self.save_part(source, id)?);
            }
        }
        for entity in &entities {
            self.keep_handle(*entity);
        }
        Ok(Snapshot {
            entities,
            parts,
            prefabs: self.prefabs.clone(),
        })
    }

    fn save_part(&self, entity: Entity, id: &str) -> Result<Option<Part>, EcsError> {
        let saved = self.save_component(entity, id).transpose()?;
        Ok(saved.map(|saved| Part {
            entity,
            component: id.to_owned(),
            saved,
        }))
    }

    /// Replaces every entity with those of the snapshot, under the handles they had. Their
    /// components count as added, but what callbacks want to do about it is dropped: the
    /// snapshot already has the result.
    ///
    /// A component that changed since, and cannot take its old value, is left out. Returns
    /// why.
    pub fn go_back(&mut self, snapshot: Snapshot) -> Vec<EcsError> {
        self.despawn_all();
        self.prefabs = snapshot.prefabs;
        let mut errors = Vec::new();
        for entity in snapshot.entities {
            errors.extend(self.restore(entity).err());
        }
        for part in snapshot.parts {
            let result = self.restore_component(part.entity, &part.component, part.saved);
            errors.extend(result.err());
        }
        self.forget_changes();
        errors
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
