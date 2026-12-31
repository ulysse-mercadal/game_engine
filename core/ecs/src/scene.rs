//! Everything that is in a world, to write in a file.

use crate::Component;
use crate::activity::Inactive;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::prefab::{Prefab, PrefabInstance, SavedComponent};
use crate::relation::ChildOf;
use crate::world::{World, invalid_value};
use bevy_reflect::Reflect;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

/// Saved entities. An [`Entity`] stored in a component is the number of another one, made
/// by [`Prefab::reference`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// Components by id, for each entity.
    pub entities: BTreeMap<u32, BTreeMap<String, SavedComponent>>,
}

/// Number of an entity in the scene that it comes from. It stays the same from one save
/// to the next, so that a file only changes where the scene did.
#[derive(Component, Reflect, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[component(id = "engine.scene_number", always_active, transient)]
pub struct SceneNumber(pub u32);

impl World {
    /// Copies every entity. References to entities that died are not kept, nor are
    /// components made with `#[component(id = "...", transient)]`.
    ///
    /// # Errors
    ///
    /// Fails if a component cannot be saved.
    pub fn save_scene(&mut self) -> Result<Scene, EcsError> {
        let numbers = self.number_entities()?;
        let references: HashMap<_, _> = numbers
            .iter()
            .map(|(number, entity)| (*entity, Prefab::reference(*number)))
            .collect();
        let mut scene = Scene::default();
        for (number, entity) in numbers {
            let mut components = BTreeMap::new();
            for id in self.lasting_ids(entity) {
                let Some(saved) = self.save_component(entity, id).transpose()? else {
                    continue;
                };
                if let Some(saved) = self.convert_references(id, saved, &references)? {
                    components.insert(id.to_owned(), saved);
                }
            }
            scene.entities.insert(number, components);
        }
        Ok(scene)
    }

    /// Adds the entities of a scene to the world. Returns them. Nothing changes on error.
    ///
    /// # Arguments
    ///
    /// * `scene` - The scene.
    ///
    /// # Errors
    ///
    /// Fails if a component is unknown, comes from a newer version, cannot be read, or
    /// points to an entity that is not in the scene, or if a relation closes a cycle.
    pub fn load_scene(&mut self, scene: &Scene) -> Result<Vec<Entity>, EcsError> {
        let mut entities = Vec::with_capacity(scene.entities.len());
        let result = self.fill_scene(scene, &mut entities);
        if let Err(error) = result {
            for entity in entities {
                self.despawn(entity);
            }
            return Err(error);
        }
        Ok(entities)
    }

    /// Spawns the entities of a scene, then adds their components. Those that belong to
    /// the ECS are known even if nothing declared them.
    ///
    /// # Arguments
    ///
    /// * `scene` - The scene.
    /// * `entities` - Receives the entities, even on error.
    fn fill_scene(&mut self, scene: &Scene, entities: &mut Vec<Entity>) -> Result<(), EcsError> {
        self.components.register_builtin::<SceneNumber>()?;
        self.components.register_builtin::<ChildOf>()?;
        self.components.register_builtin::<Inactive>()?;
        self.components.register_builtin::<PrefabInstance>()?;
        let mut references = HashMap::new();
        entities.extend(self.spawn_in_order(scene.entities.len()));
        for (number, entity) in scene.entities.keys().zip(&*entities) {
            self.insert(*entity, SceneNumber(*number))?;
            references.insert(Prefab::reference(*number), *entity);
        }
        for (entity, components) in entities.iter().zip(scene.entities.values()) {
            for (id, saved) in components {
                if let Some(saved) = self.read_saved(id, saved.clone(), &references)? {
                    self.insert_value(*entity, id, saved.value)?;
                    self.set_enabled_by_id(*entity, id, saved.enabled);
                }
            }
        }
        Ok(())
    }

    /// The same as [`World::convert_references`], for what comes from a file. Refuses what would
    /// be lost without a word: data from a newer version, and links to entities that are not in
    /// the file.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the component.
    /// * `saved` - The saved component.
    /// * `references` - Entity that takes the place of each entity of the scene.
    ///
    /// # Errors
    ///
    /// Fails if it comes from a newer version of the component, or points to an entity that is
    /// not in the scene.
    fn read_saved(
        &self,
        id: &str,
        saved: SavedComponent,
        references: &HashMap<Entity, Entity>,
    ) -> Result<Option<SavedComponent>, EcsError> {
        let known = self.descriptor(id)?.version;
        if saved.version > known {
            let message = format!("version {} is newer than {known}", saved.version);
            return Err(invalid_value(id, message));
        }
        let missing = Cell::new(None);
        let find = |entity| {
            let found = references.get(&entity).copied();
            if found.is_none() && entity != Entity::default() {
                missing.set(Some(entity));
            }
            found.unwrap_or_default()
        };
        let converted = self.convert_with(id, saved, &find)?;
        match missing.get() {
            Some(entity) => Err(invalid_value(
                id,
                format!("entity {} is not in the scene", entity.index()),
            )),
            None => Ok(converted),
        }
    }

    /// Replaces the entities in a component. `None` for a relation whose target is not
    /// among them.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the component.
    /// * `saved` - The saved component.
    /// * `references` - What to write in place of each entity that the component holds.
    fn convert_references(
        &self,
        id: &str,
        saved: SavedComponent,
        references: &HashMap<Entity, Entity>,
    ) -> Result<Option<SavedComponent>, EcsError> {
        let replace = |entity| {
            references
                .get(&entity)
                .copied()
                .unwrap_or(Entity::default())
        };
        self.convert_with(id, saved, &replace)
    }

    /// Replaces the entities of a component. `None` if it is a relation that lost its target.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the component.
    /// * `saved` - The saved component.
    /// * `replace` - Gives what to write for each entity.
    fn convert_with(
        &self,
        id: &str,
        saved: SavedComponent,
        replace: &dyn Fn(Entity) -> Entity,
    ) -> Result<Option<SavedComponent>, EcsError> {
        let converted = self.convert(id, saved.value, saved.version, replace)?;
        let is_lost = converted.target == Some(Entity::default());
        Ok((!is_lost).then_some(SavedComponent {
            version: self.descriptor(id)?.version,
            enabled: saved.enabled,
            value: converted.value,
        }))
    }

    /// Gives a number to every entity that has none, or the one of another entity.
    fn number_entities(&mut self) -> Result<BTreeMap<u32, Entity>, EcsError> {
        self.components.register_builtin::<SceneNumber>()?;
        let mut numbers = BTreeMap::new();
        let mut waiting = Vec::new();
        for entity in self.entities().collect::<Vec<_>>() {
            let number = self.get::<SceneNumber>(entity).map(|number| number.0);
            let is_free =
                |number: &u32| *number < Entity::MAX_INDEX && !numbers.contains_key(number);
            match number.filter(is_free) {
                Some(number) => _ = numbers.insert(number, entity),
                None => waiting.push(entity),
            }
        }
        let first = numbers.keys().last().map_or(0, |last| last + 1);
        for (number, entity) in (first..).zip(waiting) {
            self.insert(entity, SceneNumber(number))?;
            numbers.insert(number, entity);
        }
        Ok(numbers)
    }
}
