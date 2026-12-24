use crate::component::{Component, ComponentDescriptor};
use crate::error::EcsError;
use crate::event::SubscriptionId;
use crate::observer::{Lifecycle, Observer};
use crate::storage::{AnyColumn, Column};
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
}

struct Entry {
    descriptor: ComponentDescriptor,
    column: Box<dyn AnyColumn>,
    observers: Vec<Observer>,
}

impl Components {
    pub fn register(&mut self, descriptor: ComponentDescriptor) -> Result<usize, EcsError> {
        if let Some(index) = self.by_id.get(descriptor.id) {
            let registered = &self.entries[*index].descriptor;
            if registered.is_same_type(&descriptor) {
                return Ok(*index);
            }
            return Err(EcsError::ComponentConflict {
                id: descriptor.id,
                registered: registered.type_name,
                given: descriptor.type_name,
            });
        }
        let index = self.entries.len();
        self.entries.push(Entry {
            descriptor,
            column: (descriptor.new_column)(),
            observers: Vec::new(),
        });
        self.by_type.insert(descriptor.type_id, index);
        self.by_id.insert(descriptor.id, index);
        Ok(index)
    }

    pub fn register_type<T: Component>(&mut self) -> Result<usize, EcsError> {
        match self.by_type.get(&TypeId::of::<T>()) {
            Some(index) if self.entries[*index].descriptor.schema == T::schema() => Ok(*index),
            _ => self.register(ComponentDescriptor::of::<T>()),
        }
    }

    /// Panics if `T` was registered with another memory layout, which happens
    /// when a plugin still runs code built against an older version of `T`.
    pub fn index_of<T: Component>(&self) -> Option<usize> {
        let index = *self.by_type.get(&TypeId::of::<T>())?;
        assert!(
            self.entries[index].descriptor.schema == T::schema(),
            "component `{}` changed since this code was compiled",
            T::ID
        );
        Some(index)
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

fn already_borrowed(id: &str) -> ! {
    panic!("component `{id}` is already borrowed by another query")
}
