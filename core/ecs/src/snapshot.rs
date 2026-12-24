//! Keeps a world aside, to come back to it.

use crate::entity::Entity;
use crate::error::EcsError;
use crate::prefab::SavedComponent;
use crate::world::World;

/// Every entity of a world, as they were at some moment.
pub struct Snapshot {
    entities: Vec<Entity>,
    /// Relations come last, once their targets are complete.
    parts: Vec<Part>,
}

struct Part {
    entity: Entity,
    component: String,
    saved: SavedComponent,
}

impl World {
    /// Copies every entity, to come back to them with [`World::go_back`].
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
        Ok(Snapshot { entities, parts })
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
    /// components count as added.
    ///
    /// A component that changed since, and cannot take its old value, is left out. Returns
    /// why.
    pub fn go_back(&mut self, snapshot: Snapshot) -> Vec<EcsError> {
        for entity in self.entities().collect::<Vec<_>>() {
            self.despawn(entity);
        }
        let mut errors = Vec::new();
        for entity in snapshot.entities {
            errors.extend(self.restore(entity).err());
        }
        for part in snapshot.parts {
            let result = self.restore_component(part.entity, &part.component, part.saved);
            errors.extend(result.err());
        }
        errors
    }
}
