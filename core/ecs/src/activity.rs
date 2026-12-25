//! Entities that are put aside with everything below them.

use crate::Component;
use crate::entity::Entity;
use crate::relation::ChildOf;
use crate::world::World;
use bevy_reflect::Reflect;

/// Puts an entity and its children aside: queries stop seeing their components, as if
/// each one was disabled. The components keep their own state, and get it back once this
/// one is removed or disabled.
///
/// Components made with `#[component(id = "...", always_active)]` are still seen.
#[derive(Component, Reflect, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[component(id = "engine.inactive", always_active)]
pub struct Inactive;

/// Activity of entities.
impl World {
    /// Whether neither the entity nor one of its parents is [`Inactive`].
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn is_active(&self, entity: Entity) -> bool {
        !self.inactive.contains(&entity)
    }

    /// Whether this component can change which entities are active.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    pub(crate) fn decides_activity(&self, component: usize) -> bool {
        matches!(self.components.id_of(component), Inactive::ID | ChildOf::ID)
    }

    /// Works out again whether an entity and those below it are active. Call it after
    /// [`Inactive`] or the parent of an entity changed.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub(crate) fn update_activity(&mut self, entity: Entity) {
        let mut waiting = vec![entity];
        while let Some(entity) = waiting.pop() {
            let is_active = !self.should_be_inactive(entity);
            if is_active == self.is_active(entity) {
                continue;
            }
            match is_active {
                true => self.inactive.remove(&entity),
                false => self.inactive.insert(entity),
            };
            for component in self.masks.components(entity) {
                self.set_component_active(component, entity, is_active);
            }
            waiting.extend_from_slice(self.sources::<ChildOf>(entity));
        }
    }

    /// Whether an entity is turned off, or below one that is not active.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn should_be_inactive(&self, entity: Entity) -> bool {
        let parent = self.get::<ChildOf>(entity).map(|link| link.0);
        self.is_enabled::<Inactive>(entity) == Some(true)
            || parent.is_some_and(|parent| self.inactive.contains(&parent))
    }

    /// Applies the state of its entity to a component that was just attached.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    /// * `entity` - The entity.
    pub(crate) fn follow_activity(&mut self, component: usize, entity: Entity) {
        if !self.is_active(entity) {
            self.set_component_active(component, entity, false);
        }
    }

    /// Same as [`World::follow_activity`] for a storage that was just rebuilt. Observers
    /// are not told, since nothing changed for them.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    pub(crate) fn restore_activity(&mut self, component: usize) {
        if self.components.descriptor(component).is_always_active {
            return;
        }
        let tick = self.advance_tick();
        for entity in &self.inactive {
            self.components.leave_group(component, *entity);
            let column = self.components.column_mut(component);
            column.set_active(*entity, false, tick);
        }
    }

    /// Shows or hides a component of an entity from the queries. Nothing happens for
    /// those that are always active.
    ///
    /// # Arguments
    ///
    /// * `component` - Index of the component.
    /// * `entity` - The entity.
    /// * `active` - Whether the entity is active.
    fn set_component_active(&mut self, component: usize, entity: Entity, active: bool) {
        if self.components.descriptor(component).is_always_active {
            return;
        }
        self.change_visibility(component, entity, active, |column, tick| {
            column.set_active(entity, active, tick)
        });
    }
}
