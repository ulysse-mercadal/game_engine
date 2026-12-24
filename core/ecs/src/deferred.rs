use crate::bundle::Bundle;
use crate::component::Component;
use crate::entity::{Entities, Entity};
use crate::error::EcsError;
use crate::event::{Event, Events};
use crate::world::World;
use std::any::{Any, TypeId};

type Operation = Box<dyn FnOnce(&mut World) + Send + Sync>;

/// Changes waiting for the next synchronization point.
#[derive(Default)]
pub(crate) struct DeferredQueue {
    operations: Vec<Operation>,
    /// A system emits a handful of types, and the order must not depend on a hash.
    events: Vec<(TypeId, Box<dyn EventBatch>)>,
    reserved: Vec<Entity>,
}

impl DeferredQueue {
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty() && self.events.iter().all(|(_, batch)| batch.is_empty())
    }

    pub fn apply(&mut self, world: &mut World) {
        self.reserved.clear();
        for operation in self.operations.drain(..) {
            operation(world);
        }
        for (_, batch) in &mut self.events {
            batch.move_to(&mut world.events);
        }
    }

    fn batch<E: Event>(&mut self) -> &mut dyn EventBatch {
        let type_id = TypeId::of::<E>();
        let position = self.events.iter().position(|(id, _)| *id == type_id);
        let position = position.unwrap_or_else(|| {
            self.events.push((type_id, Box::new(Vec::<E>::new())));
            self.events.len() - 1
        });
        &mut *self.events[position].1
    }

    /// Drops every change, including the entities already reserved.
    pub fn discard(&mut self, world: &mut World) {
        self.operations.clear();
        self.events.clear();
        for entity in self.reserved.drain(..) {
            world.despawn(entity);
        }
    }
}

/// Records changes to apply once no system is running.
///
/// Changes aimed at an entity that died in the meantime are ignored.
pub struct Deferred<'a> {
    entities: &'a Entities,
    queue: &'a mut DeferredQueue,
}

impl<'a> Deferred<'a> {
    pub(crate) fn new(entities: &'a Entities, queue: &'a mut DeferredQueue) -> Self {
        Self { entities, queue }
    }

    /// The handle can be used right away in other deferred changes.
    pub fn spawn(&mut self, bundle: impl Bundle) -> Entity {
        let entity = self.entities.reserve();
        self.queue.reserved.push(entity);
        self.insert(entity, bundle);
        entity
    }

    pub fn despawn(&mut self, entity: Entity) {
        self.run(move |world| {
            world.despawn(entity);
        });
    }

    pub fn insert(&mut self, entity: Entity, bundle: impl Bundle) {
        self.run(move |world| match bundle.insert(world, entity) {
            Ok(()) | Err(EcsError::DeadEntity(_)) => {}
            Err(error) => panic!("{error}"),
        });
    }

    pub fn remove<T: Component>(&mut self, entity: Entity) {
        self.run(move |world| {
            world.remove::<T>(entity);
        });
    }

    pub fn set_enabled<T: Component>(&mut self, entity: Entity, enabled: bool) {
        self.run(move |world| {
            world.set_enabled::<T>(entity, enabled);
        });
    }

    pub fn emit<E: Event>(&mut self, event: E) {
        self.queue
            .batch::<E>()
            .as_any_mut()
            .downcast_mut::<Vec<E>>()
            .expect("an event batch only holds its own type")
            .push(event);
    }

    /// Runs any other change to the world.
    pub fn run(&mut self, operation: impl FnOnce(&mut World) + Send + Sync + 'static) {
        self.queue.operations.push(Box::new(operation));
    }
}

trait EventBatch: Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn is_empty(&self) -> bool;
    fn move_to(&mut self, events: &mut Events);
}

impl<E: Event> EventBatch for Vec<E> {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn is_empty(&self) -> bool {
        self.is_empty()
    }

    fn move_to(&mut self, events: &mut Events) {
        if !self.is_empty() {
            events.append(self);
        }
    }
}
