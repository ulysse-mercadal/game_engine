use crate::component::{Component, ComponentDescriptor};
use crate::error::EcsError;
use crate::event::SubscriptionId;
use crate::observer::{Lifecycle, Observer};
use crate::panic::drop_safely;
use crate::storage::{AnyColumn, Column};
use crate::tick::Tick;
use crate::type_map::TypeMap;
use crate::world::ComponentStats;
use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use std::any::TypeId;
use std::collections::HashMap;

/// Every registered component type with its storage.
#[derive(Default)]
pub(crate) struct Components {
    entries: Vec<Entry>,
    by_type: TypeMap<usize>,
    by_id: HashMap<&'static str, usize>,
    /// Refuses the components that are not registered yet.
    pub closed: bool,
}

struct Entry {
    descriptor: ComponentDescriptor,
    column: Box<dyn AnyColumn>,
    observers: Vec<Observer>,
}

/// Storages rebuilt for new definitions of their components, ready to be put in
/// the world.
pub struct PreparedComponents {
    columns: Vec<(ComponentDescriptor, Box<dyn AnyColumn>)>,
}

impl Components {
    /// Rebuilds the storage of each component through saved values, which never
    /// reuses the memory of the old one. Changes nothing by itself.
    pub fn prepare(
        &mut self,
        descriptors: &[ComponentDescriptor],
        tick: Tick,
    ) -> Result<PreparedComponents, EcsError> {
        let mut columns = Vec::with_capacity(descriptors.len());
        for descriptor in descriptors {
            self.check_owner(descriptor, descriptors)?;
            check_savable(descriptor)?;
            columns.push((*descriptor, self.rebuild(descriptor, tick)?));
        }
        Ok(PreparedComponents { columns })
    }

    pub fn commit(&mut self, prepared: PreparedComponents) {
        for (descriptor, column) in prepared.columns {
            let Some(index) = self.position(&descriptor) else {
                self.add(descriptor, column);
                continue;
            };
            let entry = &mut self.entries[index];
            entry.descriptor = descriptor;
            drop_safely(std::mem::replace(&mut entry.column, column));
        }
        let descriptors = || {
            self.entries
                .iter()
                .map(|entry| entry.descriptor)
                .enumerate()
        };
        let by_type = descriptors().map(|(index, descriptor)| (descriptor.type_id, index));
        let by_id = descriptors().map(|(index, descriptor)| (descriptor.id, index));
        self.by_type = by_type.collect();
        self.by_id = by_id.collect();
    }

    /// Storage that a new definition takes over: the one with the same id, or
    /// else the one of the same type if its id was renamed.
    fn position(&self, descriptor: &ComponentDescriptor) -> Option<usize> {
        let index = self.by_id.get(descriptor.id);
        index
            .or_else(|| self.by_type.get(&descriptor.type_id))
            .copied()
    }

    fn rebuild(
        &mut self,
        descriptor: &ComponentDescriptor,
        tick: Tick,
    ) -> Result<Box<dyn AnyColumn>, EcsError> {
        let Some(index) = self.position(descriptor) else {
            return Ok((descriptor.new_column)());
        };
        let entry = &mut self.entries[index];
        let rows = entry.column.save();
        rows.and_then(|rows| (descriptor.load_column)(rows, entry.descriptor.version, tick))
            .map_err(|message| EcsError::Migration {
                id: descriptor.id,
                message,
            })
    }

    /// Two components cannot use the same type or the same id. A type may change
    /// its id, as long as the new one is free.
    fn check_owner(
        &self,
        given: &ComponentDescriptor,
        batch: &[ComponentDescriptor],
    ) -> Result<(), EcsError> {
        for other in batch {
            if other.id == given.id || other.is_same_type(given) {
                check_same(other, given)?;
            }
        }
        let is_replaced = |id| batch.iter().any(|descriptor| descriptor.id == id);
        let is_new_id = !self.by_id.contains_key(given.id);
        let registered = (self.entries.iter().map(|entry| &entry.descriptor))
            .find(|registered| registered.is_same_type(given));
        match registered {
            Some(registered) if is_new_id == is_replaced(registered.id) => {
                Err(conflict(registered, given))
            }
            _ => Ok(()),
        }
    }

    fn add(&mut self, descriptor: ComponentDescriptor, column: Box<dyn AnyColumn>) -> usize {
        let index = self.entries.len();
        self.entries.push(Entry {
            descriptor,
            column,
            observers: Vec::new(),
        });
        self.by_type.insert(descriptor.type_id, index);
        self.by_id.insert(descriptor.id, index);
        index
    }

    pub fn register(&mut self, descriptor: ComponentDescriptor) -> Result<usize, EcsError> {
        let known = self.by_id.get(descriptor.id);
        if let Some(index) = known.or_else(|| self.by_type.get(&descriptor.type_id)) {
            let registered = &self.entries[*index].descriptor;
            return check_same(registered, &descriptor).map(|()| *index);
        }
        if self.closed {
            return Err(EcsError::Undeclared(descriptor.id));
        }
        Ok(self.add(descriptor, (descriptor.new_column)()))
    }

    pub fn register_type<T: Component>(&mut self) -> Result<usize, EcsError> {
        match self.by_type.get(&TypeId::of::<T>()) {
            Some(index) if self.entries[*index].descriptor.describes::<T>() => Ok(*index),
            _ => self.register(ComponentDescriptor::of::<T>()),
        }
    }

    /// Panics if `T` was registered with another definition, which happens
    /// when a plugin still runs code built against an older version of `T`.
    pub fn index_of<T: Component>(&self) -> Option<usize> {
        let index = *self.by_type.get(&TypeId::of::<T>())?;
        assert!(
            self.entries[index].descriptor.describes::<T>(),
            "component `{}` changed since this code was compiled",
            T::ID
        );
        Some(index)
    }

    pub fn descriptors(&self) -> impl Iterator<Item = &ComponentDescriptor> + '_ {
        self.entries.iter().map(|entry| &entry.descriptor)
    }

    pub fn column(&self, id: &str) -> Option<&dyn AnyColumn> {
        let index = self.by_id.get(id)?;
        Some(&*self.entries[*index].column)
    }

    pub fn column_mut(&mut self, index: usize) -> &mut dyn AnyColumn {
        &mut *self.entries[index].column
    }

    /// `index` must come from [`Components::index_of`] with the same type.
    pub fn typed_mut<T: Component>(&mut self, index: usize) -> &mut Column<T> {
        self.entries[index]
            .column
            .as_any_mut()
            .downcast_mut::<AtomicRefCell<Column<T>>>()
            .expect("the index belongs to this component type")
            .get_mut()
    }

    /// `None` if the component is not registered. Panics if it is being written.
    pub fn borrow<T: Component>(&self) -> Option<AtomicRef<'_, Column<T>>> {
        let guard = self.cell::<T>()?.try_borrow();
        Some(guard.unwrap_or_else(|_| already_borrowed(T::ID)))
    }

    /// `None` if the component is not registered. Panics if it is borrowed.
    pub fn borrow_mut<T: Component>(&self) -> Option<AtomicRefMut<'_, Column<T>>> {
        let guard = self.cell::<T>()?.try_borrow_mut();
        Some(guard.unwrap_or_else(|_| already_borrowed(T::ID)))
    }

    pub fn is_observed(&self, index: usize) -> bool {
        !self.entries[index].observers.is_empty()
    }

    pub fn observers(&self, index: usize, moment: Lifecycle) -> impl Iterator<Item = &Observer> {
        self.entries[index]
            .observers
            .iter()
            .filter(move |observer| observer.moment == moment)
    }

    pub fn add_observer(&mut self, index: usize, observer: Observer) {
        self.entries[index].observers.push(observer);
    }

    pub fn remove_observer(&mut self, id: SubscriptionId) -> bool {
        self.entries.iter_mut().any(|entry| {
            let count = entry.observers.len();
            entry.observers.retain(|observer| observer.id != id);
            entry.observers.len() < count
        })
    }

    pub fn stats(&mut self) -> Vec<ComponentStats> {
        self.entries
            .iter_mut()
            .map(|entry| ComponentStats {
                id: entry.descriptor.id,
                count: entry.column.len(),
                memory_bytes: entry.column.memory_bytes(),
            })
            .collect()
    }

    fn cell<T: Component>(&self) -> Option<&AtomicRefCell<Column<T>>> {
        let index = self.index_of::<T>()?;
        self.entries[index].column.as_any().downcast_ref()
    }
}

fn check_savable(descriptor: &ComponentDescriptor) -> Result<(), EcsError> {
    (descriptor.check_savable)().map_err(|message| EcsError::Migration {
        id: descriptor.id,
        message,
    })
}

fn check_same(
    registered: &ComponentDescriptor,
    given: &ComponentDescriptor,
) -> Result<(), EcsError> {
    if registered.type_id != given.type_id || registered.id != given.id {
        return Err(conflict(registered, given));
    }
    if !registered.is_same_definition(given) {
        return Err(EcsError::ComponentOutdated {
            id: given.id,
            registered: registered.version,
            given: given.version,
        });
    }
    Ok(())
}

fn conflict(registered: &ComponentDescriptor, given: &ComponentDescriptor) -> EcsError {
    EcsError::ComponentConflict {
        id: given.id,
        registered: registered.type_name,
        given: given.type_name,
    }
}

fn already_borrowed(id: &str) -> ! {
    panic!("component `{id}` is already borrowed by another query")
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_reflect::Reflect;
    use ecs::Component;

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.angle", version = 2)]
    struct Angle(f32);

    #[test]
    fn new_version_with_the_same_fields_must_be_migrated() {
        let mut components = Components::default();
        let old = ComponentDescriptor {
            version: 1,
            ..ComponentDescriptor::of::<Angle>()
        };
        components.register(old).unwrap();

        let outdated = Err(EcsError::ComponentOutdated {
            id: "test.angle",
            registered: 1,
            given: 2,
        });
        assert_eq!(components.register_type::<Angle>(), outdated);
    }

    #[test]
    fn a_type_has_a_single_id() {
        let mut components = Components::default();
        let renamed = ComponentDescriptor {
            id: "test.rotation",
            ..ComponentDescriptor::of::<Angle>()
        };
        components.register(renamed).unwrap();
        assert!(matches!(
            components.register_type::<Angle>(),
            Err(EcsError::ComponentConflict { .. })
        ));
    }
}
