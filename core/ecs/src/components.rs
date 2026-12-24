use crate::component::{Component, ComponentDescriptor};
use crate::entity::Entity;
use crate::error::EcsError;
use crate::event::SubscriptionId;
use crate::groups::Groups;
use crate::observer::{Lifecycle, Observer};
use crate::panic::drop_safely;
use crate::relation::{Links, OnTargetDespawn, dependents};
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
    /// Ids that components had before a reload.
    former_ids: HashMap<&'static str, usize>,
    pub groups: Groups,
    /// Components that are relations.
    relations: Vec<usize>,
    /// Refuses the components that are not registered yet.
    pub closed: bool,
}

struct Entry {
    descriptor: ComponentDescriptor,
    column: Box<dyn AnyColumn>,
    observers: Vec<Observer>,
    /// Only used by relations.
    links: Links,
}

/// Storages rebuilt for new definitions of their components, ready to be put in
/// the world.
pub struct PreparedComponents {
    columns: Vec<PreparedColumn>,
}

struct PreparedColumn {
    descriptor: ComponentDescriptor,
    column: Box<dyn AnyColumn>,
    /// Entry it replaces, if any.
    index: Option<usize>,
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
            check_batch(descriptor, descriptors)?;
            check_savable(descriptor)?;
            let index = self.predecessor(descriptor, descriptors)?;
            columns.push(PreparedColumn {
                descriptor: *descriptor,
                column: self.rebuild(index, descriptor, tick)?,
                index,
            });
        }
        Ok(PreparedComponents { columns })
    }

    /// Returns the components that already existed, with their old id. The links of
    /// relations are to be made again.
    pub fn commit(&mut self, prepared: PreparedComponents) -> Vec<(usize, &'static str)> {
        let replaced = prepared.columns.iter().filter_map(|column| column.index);
        let replaced: Vec<_> = replaced.map(|index| (index, self.id_of(index))).collect();
        self.former_ids
            .extend(replaced.iter().map(|(index, id)| (*id, *index)));
        for prepared in prepared.columns {
            let Some(index) = prepared.index else {
                self.add(prepared.descriptor, prepared.column);
                continue;
            };
            let entry = &mut self.entries[index];
            entry.descriptor = prepared.descriptor;
            drop_safely(std::mem::replace(&mut entry.column, prepared.column));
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
        let relations = descriptors().filter(|(_, descriptor)| descriptor.relation.is_some());
        self.relations = relations.map(|(index, _)| index).collect();
        self.refill_groups();
        replaced
    }

    /// Entry whose data goes to this definition. It follows the type, which may
    /// have changed its id. Without one, it goes to the new type that took the id.
    fn predecessor(
        &self,
        given: &ComponentDescriptor,
        batch: &[ComponentDescriptor],
    ) -> Result<Option<usize>, EcsError> {
        let same_type = self.by_type.get(&given.type_id).copied();
        let same_id = self.by_id.get(given.id).copied().filter(|index| {
            let registered = &self.entries[*index].descriptor;
            registered.is_same_type(given)
                || !batch.iter().any(|other| other.is_same_type(registered))
        });
        match (same_type, same_id) {
            (Some(moved), Some(replaced)) if moved != replaced => {
                Err(conflict(&self.entries[replaced].descriptor, given))
            }
            (same_type, same_id) => Ok(same_type.or(same_id)),
        }
    }

    fn rebuild(
        &mut self,
        index: Option<usize>,
        descriptor: &ComponentDescriptor,
        tick: Tick,
    ) -> Result<Box<dyn AnyColumn>, EcsError> {
        let Some(index) = index else {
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

    fn add(&mut self, descriptor: ComponentDescriptor, column: Box<dyn AnyColumn>) -> usize {
        let index = self.entries.len();
        self.entries.push(Entry {
            descriptor,
            column,
            observers: Vec::new(),
            links: Links::default(),
        });
        if descriptor.relation.is_some() {
            self.relations.push(index);
        }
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

    /// For components that belong to the ECS, allowed even if nothing declared them.
    pub fn register_builtin<T: Component>(&mut self) -> Result<usize, EcsError> {
        let closed = std::mem::replace(&mut self.closed, false);
        let index = self.register_type::<T>();
        self.closed = closed;
        index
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

    pub fn index_by_id(&self, id: &str) -> Option<usize> {
        let index = self.by_id.get(id).or_else(|| self.former_ids.get(id));
        index.copied()
    }

    /// Each id that is not used anymore, with the one that replaced it.
    pub fn renamed(&self) -> HashMap<&str, &str> {
        let former = self.former_ids.iter();
        let former = former.filter(|(id, _)| !self.by_id.contains_key(*id));
        former
            .map(|(id, index)| (*id, self.id_of(*index)))
            .collect()
    }

    pub fn descriptor(&self, index: usize) -> &ComponentDescriptor {
        &self.entries[index].descriptor
    }

    pub fn column(&self, id: &str) -> Option<&dyn AnyColumn> {
        Some(&*self.entries[self.index_by_id(id)?].column)
    }

    pub fn id_of(&self, index: usize) -> &'static str {
        self.entries[index].descriptor.id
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

    pub fn relations(&self) -> &[usize] {
        &self.relations
    }

    pub fn relation(&self, index: usize) -> Option<OnTargetDespawn> {
        self.entries[index].descriptor.relation
    }

    pub fn links(&self, index: usize) -> &Links {
        &self.entries[index].links
    }

    pub fn links_mut(&mut self, index: usize) -> &mut Links {
        &mut self.entries[index].links
    }

    /// Entities that die with this one, each before those it depends on.
    pub fn dependents(&self, entity: Entity) -> Vec<Entity> {
        if self.direct_dependents(entity).next().is_none() {
            return Vec::new();
        }
        dependents(entity, |entity, visit| {
            self.direct_dependents(entity).for_each(visit);
        })
    }

    pub fn direct_dependents(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        let owning = |index: &&usize| self.relation(**index) == Some(OnTargetDespawn::Despawn);
        let owning = self.relations.iter().filter(owning);
        owning
            .flat_map(move |index| self.links(*index).sources(entity))
            .copied()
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
                memory_bytes: entry.column.memory_bytes() + entry.links.memory_bytes(),
            })
            .collect()
    }

    fn cell<T: Component>(&self) -> Option<&AtomicRefCell<Column<T>>> {
        let index = self.index_of::<T>()?;
        self.entries[index].column.as_any().downcast_ref()
    }
}

/// Two components of a batch cannot share a type or an id.
fn check_batch(given: &ComponentDescriptor, batch: &[ComponentDescriptor]) -> Result<(), EcsError> {
    batch
        .iter()
        .filter(|other| other.id == given.id || other.is_same_type(given))
        .try_for_each(|other| check_same(other, given))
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
    fn a_rebuilt_storage_is_put_back_in_its_group() {
        #[derive(Component, Reflect, Default)]
        #[component(id = "test.speed")]
        struct Speed(f32);

        let mut components = Components::default();
        let descriptors = [
            ComponentDescriptor::of::<Angle>(),
            ComponentDescriptor::of::<Speed>(),
        ];
        components.add_group(&descriptors).unwrap();
        let prepared = components.prepare(&descriptors[..1], Tick::default());
        components.commit(prepared.unwrap());
        assert!(components.borrow::<Angle>().unwrap().members().is_some());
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
