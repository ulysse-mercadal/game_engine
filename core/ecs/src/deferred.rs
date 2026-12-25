use crate::bundle::Bundle;
use crate::component::Component;
use crate::entity::{Entities, Entity};
use crate::error::EcsError;
use crate::event::{Event, Events};
use crate::panic::{catch_panic, drop_safely};
use crate::world::World;
use std::any::{Any, TypeId};

type Operation = Box<dyn FnOnce(&mut World) -> Result<(), EcsError> + Send + Sync>;

/// Changes waiting for the next synchronization point.
#[derive(Default)]
pub(crate) struct DeferredQueue {
    operations: Vec<Operation>,
    /// A system emits a handful of types, and the order must not depend on a hash.
    events: Vec<(TypeId, Box<dyn EventBatch>)>,
    reserved: Vec<Entity>,
}

impl DeferredQueue {
    /// Whether there is nothing to apply.
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty() && self.events.iter().all(|(_, batch)| batch.is_empty())
    }

    /// Runs every change, even if some fail, and returns the first error.
    ///
    /// # Arguments
    ///
    /// * `world` - The world to change.
    ///
    /// # Errors
    ///
    /// Returns the message of the first change that failed or panicked.
    pub fn apply(&mut self, world: &mut World) -> Result<(), String> {
        let mut result = Ok(());
        for operation in self.operations.drain(..) {
            result = result.and(run_operation(operation, world));
        }
        for (_, batch) in &mut self.events {
            result = result.and(catch_panic(|| batch.move_to(&mut world.events)));
        }
        self.reserved.clear();
        result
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

    /// Drops the events that were not sent yet.
    pub fn clear_events(&mut self) {
        for (_, mut batch) in self.events.drain(..) {
            batch.clear();
        }
    }

    /// Drops every change, including the entities already reserved.
    ///
    /// # Arguments
    ///
    /// * `world` - The world where the entities were reserved.
    pub fn discard(&mut self, world: &mut World) {
        self.operations.drain(..).for_each(drop_safely);
        self.clear_events();
        for entity in self.reserved.drain(..) {
            world.despawn(entity);
        }
    }
}

/// Runs one change, and turns an error or a panic into a message.
///
/// # Arguments
///
/// * `operation` - The change.
/// * `world` - The world to change.
fn run_operation(operation: Operation, world: &mut World) -> Result<(), String> {
    catch_panic(|| operation(world))?.map_err(|error| error.to_string())
}

/// Inserts all of the bundle, or nothing. Another change may have been applied
/// between the moment this one was asked for and now, so an entity that died or a
/// cycle is not an error. Returns whether the bundle is there.
///
/// # Arguments
///
/// * `world` - The world to change.
/// * `entity` - The entity.
/// * `bundle` - The components to insert.
fn insert_late(world: &mut World, entity: Entity, bundle: impl Bundle) -> Result<bool, EcsError> {
    world.entities.flush();
    match bundle.check(world, entity) {
        Ok(()) => bundle.insert(world, entity).map(|()| true),
        Err(EcsError::DeadEntity(_) | EcsError::DeadTarget(_) | EcsError::RelationCycle { .. }) => {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// Records changes to apply once no system is running.
///
/// Changes aimed at an entity that died in the meantime are ignored. So is a whole
/// bundle, inserted or spawned, if one of its relations points to such an entity or
/// would now close a cycle.
pub struct Deferred<'a> {
    entities: &'a Entities,
    queue: &'a mut DeferredQueue,
}

impl<'a> Deferred<'a> {
    /// Makes the interface that systems use on top of a queue.
    ///
    /// # Arguments
    ///
    /// * `entities` - Where to reserve handles.
    /// * `queue` - Receives the changes.
    pub(crate) fn new(entities: &'a Entities, queue: &'a mut DeferredQueue) -> Self {
        Self { entities, queue }
    }

    /// Creates an entity, and returns its handle, which can be used right away in other
    /// deferred changes.
    ///
    /// Systems running at the same time get their handles in any order, so the same frame
    /// may number its entities differently from one run to the next.
    ///
    /// # Arguments
    ///
    /// * `bundle` - Its components.
    pub fn spawn(&mut self, bundle: impl Bundle) -> Entity {
        let entity = self.entities.reserve();
        self.queue.reserved.push(entity);
        self.push(move |world| {
            let mut guard = SpawnGuard::new(world, entity);
            guard.complete = insert_late(guard.world, entity, bundle)?;
            Ok(())
        });
        entity
    }

    /// Returns the root of the new instance, see [`World::spawn_prefab`].
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    pub fn spawn_prefab(&mut self, name: impl Into<String>) -> Entity {
        let name = name.into();
        let root = self.entities.reserve();
        self.queue.reserved.push(root);
        self.push(move |world| {
            let mut guard = SpawnGuard::new(world, root);
            guard.world.entities.flush();
            guard.world.fill_prefab(&name, root)?;
            guard.complete = true;
            Ok(())
        });
        root
    }

    /// Removes an entity and those that depend on it.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn despawn(&mut self, entity: Entity) {
        self.run(move |world| {
            world.despawn(entity);
        });
    }

    /// Adds components to an entity, or replaces them. Nothing happens if it died in
    /// the meantime.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `bundle` - The components.
    pub fn insert(&mut self, entity: Entity, bundle: impl Bundle) {
        self.push(move |world| insert_late(world, entity, bundle).map(|_| ()));
    }

    /// Removes a component from an entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn remove<T: Component>(&mut self, entity: Entity) {
        self.run(move |world| {
            world.remove::<T>(entity);
        });
    }

    /// Turns a component of an entity on or off, and keeps its value.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `enabled` - Whether queries find it.
    pub fn set_enabled<T: Component>(&mut self, entity: Entity, enabled: bool) {
        self.run(move |world| {
            world.set_enabled::<T>(entity, enabled);
        });
    }

    /// Sends an event, which can be read once the changes are applied.
    ///
    /// # Arguments
    ///
    /// * `event` - The event.
    pub fn emit<E: Event>(&mut self, event: E) {
        self.queue
            .batch::<E>()
            .as_any_mut()
            .downcast_mut::<Vec<E>>()
            .expect("an event batch only holds its own type")
            .push(event);
    }

    /// Runs any other change to the world, except adding subscribers and observers
    /// while the world is closed.
    ///
    /// # Arguments
    ///
    /// * `operation` - The change.
    pub fn run(&mut self, operation: impl FnOnce(&mut World) + Send + Sync + 'static) {
        self.push(move |world| {
            operation(world);
            Ok(())
        });
    }

    /// Adds a change that may fail to the queue.
    ///
    /// # Arguments
    ///
    /// * `operation` - The change.
    fn push(
        &mut self,
        operation: impl FnOnce(&mut World) -> Result<(), EcsError> + Send + Sync + 'static,
    ) {
        self.queue.operations.push(Box::new(operation));
    }
}

/// Despawns the entity if its components could not all be inserted.
struct SpawnGuard<'a> {
    world: &'a mut World,
    entity: Entity,
    complete: bool,
}

impl<'a> SpawnGuard<'a> {
    /// Watches over an entity until its components are there.
    ///
    /// # Arguments
    ///
    /// * `world` - The world to change.
    /// * `entity` - The entity that was reserved.
    fn new(world: &'a mut World, entity: Entity) -> Self {
        Self {
            world,
            entity,
            complete: false,
        }
    }
}

impl Drop for SpawnGuard<'_> {
    fn drop(&mut self) {
        if !self.complete {
            self.world.despawn(self.entity);
        }
    }
}

trait EventBatch: Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn is_empty(&self) -> bool;
    /// Sends the events of the batch, which is then empty.
    ///
    /// # Arguments
    ///
    /// * `events` - Receives them.
    fn move_to(&mut self, events: &mut Events);
    fn clear(&mut self);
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

    fn clear(&mut self) {
        self.drain(..).for_each(drop_safely);
    }
}
