use crate::bundle::Bundle;
use crate::component::{Component, ComponentDescriptor};
use crate::components::Components;
use crate::deferred::{Deferred, DeferredQueue};
use crate::entity::{Entities, Entity};
use crate::error::EcsError;
use crate::event::{Event, Events, SubscriptionId};
use crate::observer::{Lifecycle, Observer};
use crate::panic::catch_panic;
use crate::query::{Mut, Query, QueryData};
use crate::resource::{Resource, Resources};
use crate::storage::ComponentMasks;
use crate::tick::{Tick, Ticks};
use atomic_refcell::{AtomicRef, AtomicRefMut};
use std::sync::atomic::{AtomicU64, Ordering};

/// Observers may trigger each other. Past this many rounds in a single flush,
/// the remaining changes wait for the next one instead of hanging the frame.
const MAX_FLUSH_ROUNDS: usize = 64;

/// A subscriber or an observer that panicked and was removed.
#[derive(Clone, Debug)]
pub struct CallbackFailure {
    pub id: SubscriptionId,
    pub message: String,
}

/// Memory and size of a component's storage.
#[derive(Clone, Debug)]
pub struct ComponentStats {
    pub id: &'static str,
    pub count: usize,
    pub memory_bytes: usize,
}

/// Entities, their components, resources and events.
#[derive(Default)]
pub struct World {
    pub(crate) entities: Entities,
    pub(crate) components: Components,
    pub(crate) events: Events,
    masks: ComponentMasks,
    resources: Resources,
    pending: DeferredQueue,
    failures: Vec<CallbackFailure>,
    tick: AtomicU64,
    next_subscription: u64,
}

/// Entities and components.
impl World {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserting a component registers it too. Registering early gives a clear
    /// error when two plugins disagree on a component.
    pub fn register<T: Component>(&mut self) -> Result<(), EcsError> {
        self.register_descriptor(ComponentDescriptor::of::<T>())
    }

    pub fn register_descriptor(&mut self, descriptor: ComponentDescriptor) -> Result<(), EcsError> {
        self.components.register(descriptor).map(|_| ())
    }

    pub fn spawn(&mut self, bundle: impl Bundle) -> Result<Entity, EcsError> {
        let entity = self.entities.spawn();
        bundle
            .insert(self, entity)
            .inspect_err(|_| {
                self.despawn(entity);
            })
            .map(|()| entity)
    }

    /// Respawns an entity under the exact handle it had before, for undo and
    /// scene loading. Returns `false` if its index is in use.
    pub fn restore(&mut self, entity: Entity) -> bool {
        self.entities.restore(entity)
    }

    /// Returns `false` if the entity was already dead.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        self.entities.flush();
        if !self.entities.is_alive(entity) {
            return false;
        }
        let components = self.masks.components(entity);
        for component in &components {
            self.notify(*component, entity, Lifecycle::Removed);
        }
        for component in components {
            self.components.column_mut(component).remove(entity);
            self.masks.unset(entity, component);
        }
        self.entities.despawn(entity)
    }

    pub fn is_alive(&self, entity: Entity) -> bool {
        self.entities.is_alive(entity)
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.entities.iter()
    }

    /// Attaches a component and returns the value it replaces, if any.
    pub fn insert<T: Component>(
        &mut self,
        entity: Entity,
        value: T,
    ) -> Result<Option<T>, EcsError> {
        self.entities.flush();
        if !self.entities.is_alive(entity) {
            return Err(EcsError::DeadEntity(entity));
        }
        let component = self.components.register_type::<T>()?;
        let tick = self.advance_tick();
        let previous = self
            .components
            .typed_mut::<T>(component)
            .insert(entity, value, tick);
        if previous.is_none() {
            self.masks.set(entity, component);
            self.notify(component, entity, Lifecycle::Added);
        }
        Ok(previous)
    }

    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        let component = self.components.index_of::<T>()?;
        self.components.typed_mut::<T>(component).row(entity)?;
        self.notify(component, entity, Lifecycle::Removed);
        self.masks.unset(entity, component);
        self.components.typed_mut::<T>(component).remove(entity)
    }

    pub fn has<T: Component>(&self, entity: Entity) -> bool {
        self.get::<T>(entity).is_some()
    }

    /// Reads a component, enabled or not.
    pub fn get<T: Component>(&self, entity: Entity) -> Option<AtomicRef<'_, T>> {
        AtomicRef::filter_map(self.components.borrow::<T>()?, |column| column.get(entity))
    }

    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<Mut<'_, T>> {
        let component = self.components.index_of::<T>()?;
        let tick = self.advance_tick();
        let (value, changed) = self.components.typed_mut::<T>(component).get_mut(entity)?;
        Some(Mut::new(value, changed, tick))
    }

    /// Hides a component from queries without removing it. Returns `false` if
    /// the entity does not have it.
    pub fn set_enabled<T: Component>(&mut self, entity: Entity, enabled: bool) -> bool {
        let Some(component) = self.components.index_of::<T>() else {
            return false;
        };
        let tick = self.advance_tick();
        self.components
            .column_mut(component)
            .set_enabled(entity, enabled, tick)
    }

    pub fn is_enabled<T: Component>(&self, entity: Entity) -> Option<bool> {
        self.components.borrow::<T>()?.is_enabled(entity)
    }

    pub fn component_stats(&mut self) -> Vec<ComponentStats> {
        self.components.stats()
    }
}

/// Queries.
impl World {
    /// Every component counts as changed. Use [`World::query_since`] to only
    /// get recent changes.
    pub fn query<D: QueryData>(&self) -> Query<'_, D> {
        self.query_since(Tick::ZERO)
    }

    pub fn query_since<D: QueryData>(&self, last_run: Tick) -> Query<'_, D> {
        let this_run = self.next_tick();
        Query::new(self, Ticks { last_run, this_run })
    }

    /// Date of the latest change, to give to [`World::query_since`] later on.
    pub fn tick(&self) -> Tick {
        Tick(self.tick.load(Ordering::Relaxed))
    }

    pub(crate) fn next_tick(&self) -> Tick {
        Tick(self.tick.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn advance_tick(&mut self) -> Tick {
        *self.tick.get_mut() += 1;
        self.tick()
    }
}

/// Resources.
impl World {
    /// Returns the value it replaces, if any.
    pub fn insert_resource<R: Resource>(&mut self, resource: R) -> Option<R> {
        self.resources.insert(resource)
    }

    pub fn remove_resource<R: Resource>(&mut self) -> Option<R> {
        self.resources.remove()
    }

    pub fn remove_resource_by_id(&mut self, id: &str) -> bool {
        self.resources.remove_by_id(id)
    }

    /// Panics if the resource is being written.
    pub fn resource<R: Resource>(&self) -> Option<AtomicRef<'_, R>> {
        self.resources.get()
    }

    /// Panics if the resource is being read or written.
    pub fn resource_mut<R: Resource>(&self) -> Option<AtomicRefMut<'_, R>> {
        self.resources.get_mut()
    }
}

/// Events, observers and deferred changes.
impl World {
    pub fn emit<E: Event>(&mut self, event: E) {
        self.events.emit(event);
    }

    /// Calls `callback` for each event of this type, at the next flush.
    pub fn subscribe<E: Event>(
        &mut self,
        callback: impl Fn(&World, &E, &mut Deferred<'_>) + Send + Sync + 'static,
    ) -> SubscriptionId {
        let id = self.new_subscription();
        self.events.subscribe(id, move |world, event, queue| {
            callback(world, event, &mut Deferred::new(&world.entities, queue));
        });
        id
    }

    /// Calls `callback` when a component is attached to or detached from an entity.
    pub fn observe<T: Component>(
        &mut self,
        moment: Lifecycle,
        callback: impl Fn(&World, Entity, &mut Deferred<'_>) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, EcsError> {
        let component = self.components.register_type::<T>()?;
        let id = self.new_subscription();
        let observer = Observer {
            id,
            moment,
            callback: Box::new(move |world, entity, queue| {
                callback(world, entity, &mut Deferred::new(&world.entities, queue));
            }),
        };
        self.components.add_observer(component, observer);
        Ok(id)
    }

    /// Removes a subscriber or an observer.
    pub fn unsubscribe(&mut self, id: SubscriptionId) -> bool {
        self.events.unsubscribe(id) || self.components.remove_observer(id)
    }

    /// Changes to apply at the next flush.
    pub fn deferred(&mut self) -> Deferred<'_> {
        Deferred::new(&self.entities, &mut self.pending)
    }

    /// Applies deferred changes and gives waiting events to their subscribers.
    pub fn flush(&mut self) {
        self.entities.flush();
        for _ in 0..MAX_FLUSH_ROUNDS {
            self.dispatch_events();
            if self.pending.is_empty() {
                return;
            }
            let mut pending = std::mem::take(&mut self.pending);
            pending.apply(self);
        }
    }

    /// Starts a new event frame and drops the events of the frame before last.
    pub fn advance_events(&mut self) {
        self.events.advance();
    }

    /// Drops every event, read or not. Subscribers are kept.
    pub fn clear_events(&mut self) {
        self.events.clear();
    }

    /// Callbacks that panicked since the last call. They no longer run.
    pub fn take_failures(&mut self) -> Vec<CallbackFailure> {
        std::mem::take(&mut self.failures)
    }

    fn dispatch_events(&mut self) {
        let mut queue = std::mem::take(&mut self.pending);
        let mut failures = Vec::new();
        self.events.dispatch(|id, callback| {
            if let Err(message) = catch_panic(|| callback(self, &mut queue)) {
                failures.push(CallbackFailure { id, message });
            }
        });
        self.events.mark_dispatched();
        self.pending = queue;
        self.record_failures(failures);
    }

    fn notify(&mut self, component: usize, entity: Entity, moment: Lifecycle) {
        if !self.components.is_observed(component) {
            return;
        }
        let mut queue = std::mem::take(&mut self.pending);
        let mut failures = Vec::new();
        for observer in self.components.observers(component, moment) {
            let result = catch_panic(|| (observer.callback)(self, entity, &mut queue));
            if let Err(message) = result {
                let id = observer.id;
                failures.push(CallbackFailure { id, message });
            }
        }
        self.pending = queue;
        self.record_failures(failures);
    }

    fn record_failures(&mut self, failures: Vec<CallbackFailure>) {
        for failure in &failures {
            self.unsubscribe(failure.id);
        }
        self.failures.extend(failures);
    }

    fn new_subscription(&mut self) -> SubscriptionId {
        self.next_subscription += 1;
        SubscriptionId(self.next_subscription)
    }
}
