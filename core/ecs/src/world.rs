mod host;

pub use host::Host;

use crate::bundle::Bundle;
use crate::component::{Component, ComponentDescriptor, Value};
use crate::components::Components;
use crate::deferred::{Deferred, DeferredQueue};
use crate::entity::{Entities, Entity};
use crate::error::EcsError;
use crate::event::{Event, Events, SubscriptionId};

use crate::observer::Lifecycle;
use crate::panic::catch_panic;
use crate::persist::Converted;
use crate::prefab::{Prefab, SavedComponent};
use crate::query::{Mut, Query, QueryData};
use crate::relation::{OnTargetDespawn, Relation};
use crate::resource::{Resource, Resources};
use crate::storage::{AnyColumn, ComponentMasks};
use crate::tick::{Moment, Tick, Ticks, WorldId};
use atomic_refcell::{AtomicRef, AtomicRefMut};
use bevy_reflect::PartialReflect;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// Observers may trigger each other. Past this many rounds in a single flush,
/// the remaining changes wait for the next one instead of hanging the frame.
const MAX_FLUSH_ROUNDS: usize = 64;

/// A callback, or a change it deferred, that failed.
#[derive(Clone, Debug)]
pub struct CallbackFailure {
    /// The subscriber or observer at fault, which was removed. `None` if the
    /// change was deferred directly on the world.
    pub id: Option<SubscriptionId>,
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
    id: WorldId,
    pub(crate) entities: Entities,
    pub(crate) components: Components,
    pub(crate) events: Events,
    pub(crate) masks: ComponentMasks,
    /// Entities put aside, see [`Inactive`](crate::Inactive).
    pub(crate) inactive: HashSet<Entity>,
    pub(crate) prefabs: BTreeMap<String, Prefab>,
    resources: Resources,
    pending: DeferredQueue,
    /// Changes made by callbacks, kept apart to know which one is at fault.
    callback_changes: Vec<(SubscriptionId, DeferredQueue)>,
    failures: Vec<CallbackFailure>,
    tick: AtomicU64,
    next_subscription: u64,
}

/// Entities and components.
impl World {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn component_descriptors(&self) -> impl Iterator<Item = &ComponentDescriptor> + '_ {
        self.components.descriptors()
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

    /// Spawns empty entities, from the lowest index to the highest.
    pub(crate) fn spawn_in_order(&mut self, count: usize) -> Vec<Entity> {
        let mut entities: Vec<_> = (0..count).map(|_| self.entities.spawn()).collect();
        entities.sort_unstable();
        entities
    }

    /// Also despawns the entities that depend on it through a relation, each one
    /// before those it depends on. Disabled relations count too.
    /// Returns `false` if the entity was already dead.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        self.entities.flush();
        if !self.entities.is_alive(entity) {
            return false;
        }
        for dependent in self.components.dependents(entity) {
            self.despawn_alone(dependent);
        }
        self.despawn_alone(entity);
        true
    }

    fn despawn_alone(&mut self, entity: Entity) {
        self.detach_sources(entity);
        let components = self.masks.components(entity);
        for component in &components {
            self.notify(*component, entity, Lifecycle::Removed);
        }
        for component in components {
            self.detach(component, entity);
            let tick = self.advance_tick();
            self.components.column_mut(component).remove(entity, tick);
        }
        self.inactive.remove(&entity);
        self.entities.despawn(entity);
    }

    /// Removes the relations that point to an entity.
    fn detach_sources(&mut self, target: Entity) {
        for position in 0..self.components.relations().len() {
            let component = self.components.relations()[position];
            let sources = self.components.links(component).sources(target).to_vec();
            // From the end, which is the fast way to empty the list.
            for source in sources.into_iter().rev() {
                self.remove_untyped(component, source);
            }
        }
    }

    fn remove_untyped(&mut self, component: usize, entity: Entity) {
        self.notify(component, entity, Lifecycle::Removed);
        self.detach(component, entity);
        let tick = self.advance_tick();
        self.components.column_mut(component).remove(entity, tick);
        if self.decides_activity(component) {
            self.update_activity(entity);
        }
    }

    /// Everything to do before a component leaves its storage.
    fn detach(&mut self, component: usize, entity: Entity) {
        self.masks.unset(entity, component);
        self.components.leave_group(component, entity);
        if self.components.relation(component).is_some() {
            self.components.links_mut(component).unlink(entity);
        }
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

    /// Attaches a component and returns the value it replaces, if any. Replacing
    /// a disabled component does not enable it.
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
        let target = T::RELATION.map(|rule| (rule.target)(&value));
        if let Some(target) = target {
            self.check_link(component, entity, target)?;
            self.components.links_mut(component).link(entity, target);
        }
        let tick = self.advance_tick();
        let previous = self
            .components
            .typed_mut::<T>(component)
            .insert(entity, value, tick);
        if previous.is_none() {
            self.masks.set(entity, component);
            self.components.join_group(component, entity);
            self.notify(component, entity, Lifecycle::Added);
            self.follow_activity(component, entity);
        }
        if self.decides_activity(component) {
            self.update_activity(entity);
        }
        Ok(previous)
    }

    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        let component = self.components.index_of::<T>()?;
        self.components.typed_mut::<T>(component).row(entity)?;
        self.notify(component, entity, Lifecycle::Removed);
        self.detach(component, entity);
        let tick = self.advance_tick();
        let removed = self
            .components
            .typed_mut::<T>(component)
            .remove(entity, tick);
        if self.decides_activity(component) {
            self.update_activity(entity);
        }
        removed
    }

    pub fn has<T: Component>(&self, entity: Entity) -> bool {
        self.get::<T>(entity).is_some()
    }

    /// Reads a component, enabled or not.
    pub fn get<T: Component>(&self, entity: Entity) -> Option<AtomicRef<'_, T>> {
        AtomicRef::filter_map(self.components.borrow::<T>()?, |column| column.get(entity))
    }

    /// A relation cannot be edited in place, insert it again.
    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<Mut<'_, T>> {
        const {
            assert!(
                T::RELATION.is_none(),
                "insert a relation again to change it"
            )
        };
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
        self.set_enabled_untyped(component, entity, enabled)
    }

    fn set_enabled_untyped(&mut self, component: usize, entity: Entity, enabled: bool) -> bool {
        let changed = self.change_visibility(component, entity, enabled, |column, tick| {
            column.set_enabled(entity, enabled, tick)
        });
        if self.decides_activity(component) {
            self.update_activity(entity);
        }
        changed.is_some()
    }

    /// Changes one of the two states of a component with `change`, which returns the same
    /// as [`AnyColumn::set_enabled`]. Then tells it to those who follow the component.
    pub(crate) fn change_visibility(
        &mut self,
        component: usize,
        entity: Entity,
        is_shown: bool,
        change: impl FnOnce(&mut dyn AnyColumn, Tick) -> Option<bool>,
    ) -> Option<bool> {
        let tick = self.advance_tick();
        if !is_shown {
            self.components.leave_group(component, entity);
        }
        let changed = change(self.components.column_mut(component), tick)?;
        if changed {
            if is_shown {
                self.components.join_group(component, entity);
            }
            let moment = if is_shown {
                Lifecycle::Enabled
            } else {
                Lifecycle::Disabled
            };
            self.notify(component, entity, moment);
        }
        Some(changed)
    }

    /// Reads a component whose type is unknown, by its id. `None` if the entity
    /// does not have it.
    pub fn value(&self, entity: Entity, component: &str) -> Option<Result<Value, String>> {
        self.components.column(component)?.value(entity)
    }

    /// Whether the component itself is enabled. Queries do not see it if its entity is
    /// not active, see [`World::is_active`].
    pub fn is_enabled<T: Component>(&self, entity: Entity) -> Option<bool> {
        self.components.borrow::<T>()?.is_enabled(entity)
    }
}

/// Components whose type is unknown, by id. The id that a component had before a reload
/// still works.
impl World {
    /// Attaches a component from a saved value. Fields that are missing get their
    /// default value.
    pub fn insert_value(
        &mut self,
        entity: Entity,
        component: &str,
        value: Value,
    ) -> Result<(), EcsError> {
        let insert = self.descriptor(component)?.insert_value;
        insert(self, entity, value)
    }

    /// Reads a component without knowing its type, much faster than [`World::value`]. Returns
    /// `false` if the entity does not have it.
    pub fn inspect_by_id(
        &self,
        entity: Entity,
        component: &str,
        mut look: impl FnMut(&dyn PartialReflect),
    ) -> bool {
        let descriptor = self.descriptor(component);
        descriptor.is_ok_and(|it| (it.inspect)(self, entity, &mut look))
    }

    /// Changes a component in place without knowing its type. `change` tells whether it did
    /// something: otherwise, the component does not count as changed. Returns the same, and
    /// `false` if the entity does not have it or if it is a relation.
    pub fn edit_by_id(
        &mut self,
        entity: Entity,
        component: &str,
        mut change: impl FnMut(&mut dyn PartialReflect) -> bool,
    ) -> bool {
        let Ok(edit) = self.descriptor(component).map(|it| it.edit) else {
            return false;
        };
        edit(self, entity, &mut change)
    }

    /// See [`World::edit_by_id`].
    pub(crate) fn edit<T: Component>(
        &mut self,
        entity: Entity,
        change: &mut dyn FnMut(&mut dyn PartialReflect) -> bool,
    ) -> bool {
        // Links are kept on both sides.
        if T::RELATION.is_some() {
            return false;
        }
        let Some(component) = self.components.index_of::<T>() else {
            return false;
        };
        let tick = self.advance_tick();
        let column = self.components.typed_mut::<T>(component);
        let Some((value, changed)) = column.get_mut(entity) else {
            return false;
        };
        let is_changed = change(value);
        if is_changed {
            *changed = tick;
        }
        is_changed
    }

    /// Everything known about a registered component.
    pub fn descriptor(&self, id: &str) -> Result<&ComponentDescriptor, EcsError> {
        let index = self.components.index_by_id(id);
        let index = index.ok_or_else(|| EcsError::UnknownComponent(id.to_owned()))?;
        Ok(self.components.descriptor(index))
    }

    /// See [`convert`](crate::persist::convert).
    pub(crate) fn convert(
        &self,
        id: &str,
        value: Value,
        from: u32,
        entities: &dyn Fn(Entity) -> Entity,
    ) -> Result<Converted, EcsError> {
        (self.descriptor(id)?.convert)(value, from, entities)
            .map_err(|message| invalid_value(id, message))
    }

    /// Ids of the components of an entity, enabled or not.
    pub fn component_ids(&self, entity: Entity) -> Vec<&'static str> {
        let components = self.masks.components(entity).into_iter();
        components
            .map(|component| self.components.id_of(component))
            .collect()
    }

    /// Those that are not transient, see [`Component::TRANSIENT`].
    pub fn lasting_ids(&self, entity: Entity) -> Vec<&'static str> {
        let components = self.masks.components(entity).into_iter();
        let components = components.map(|component| self.components.descriptor(component));
        let lasting = components.filter(|component| !component.is_transient);
        lasting.map(|component| component.id).collect()
    }

    /// `None` if the entity does not have it.
    pub fn is_enabled_by_id(&self, entity: Entity, id: &str) -> Option<bool> {
        self.components.column(id)?.is_enabled(entity)
    }

    /// See [`World::set_enabled`]. Does nothing if the entity does not have it.
    pub fn set_enabled_by_id(&mut self, entity: Entity, id: &str, enabled: bool) {
        if let Some(component) = self.components.index_by_id(id) {
            self.set_enabled_untyped(component, entity, enabled);
        }
    }

    /// Does nothing if the entity does not have it.
    pub fn remove_by_id(&mut self, entity: Entity, id: &str) {
        let has = self.is_enabled_by_id(entity, id).is_some();
        if let Some(component) = self.components.index_by_id(id).filter(|_| has) {
            self.remove_untyped(component, entity);
        }
    }
}

/// Saved components.
impl World {
    /// Copies a component, to give it back later with [`World::restore_component`].
    /// `None` if the entity does not have it.
    pub fn save_component(
        &self,
        entity: Entity,
        id: &str,
    ) -> Option<Result<SavedComponent, EcsError>> {
        let version = self.descriptor(id).ok()?.version;
        let enabled = self.is_enabled_by_id(entity, id)?;
        let value = self.value(entity, id)?;
        let value = value.map_err(|message| invalid_value(id, message));
        Some(value.map(|value| SavedComponent {
            version,
            enabled,
            value,
        }))
    }

    /// The same as [`World::save_component`], with others in place of the entities that the
    /// component holds.
    ///
    /// # Arguments
    ///
    /// * `entity` - The one that has the component.
    /// * `id` - The component.
    /// * `replace` - Gives what to write for each entity.
    pub fn save_component_with(
        &self,
        entity: Entity,
        id: &str,
        replace: &dyn Fn(Entity) -> Entity,
    ) -> Option<Result<SavedComponent, EcsError>> {
        let saved = self.save_component(entity, id)?;
        Some(saved.and_then(|saved| {
            let converted = self.convert(id, saved.value, saved.version, replace)?;
            Ok(SavedComponent {
                value: converted.value,
                ..saved
            })
        }))
    }

    /// Puts a saved component on an entity, or replaces the one it has. The value is
    /// migrated if the component changed since.
    pub fn restore_component(
        &mut self,
        entity: Entity,
        id: &str,
        saved: SavedComponent,
    ) -> Result<(), EcsError> {
        let value = match self.descriptor(id)?.version == saved.version {
            true => saved.value,
            false => {
                let same = |target| target;
                self.convert(id, saved.value, saved.version, &same)?.value
            }
        };
        self.insert_value(entity, id, value)?;
        self.set_enabled_by_id(entity, id, saved.enabled);
        Ok(())
    }
}

/// Relations.
impl World {
    /// Entities that would die with this one, without itself.
    pub fn dependents(&self, entity: Entity) -> Vec<Entity> {
        self.components.dependents(entity)
    }

    /// The same, without those that only depend on another one that would die.
    ///
    /// # Arguments
    ///
    /// * `entity` - The one that would die.
    pub fn direct_dependents(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        self.components.direct_dependents(entity)
    }

    /// Every relation that points to an entity, as its source and the id of the
    /// component.
    pub fn relations_to(&self, target: Entity) -> Vec<(Entity, &'static str)> {
        let relations = self.components.relations().iter();
        relations
            .flat_map(|relation| {
                let id = self.components.id_of(*relation);
                let sources = self.components.links(*relation).sources(target);
                sources.iter().map(move |source| (*source, id))
            })
            .collect()
    }

    /// Entities whose relation `R` points to `target`, oldest link first. For
    /// [`ChildOf`](crate::ChildOf), the children of an entity.
    ///
    /// Those whose relation is disabled are included. Taking out an entity that is
    /// not among the last ones gets slower as the list grows.
    pub fn sources<R: Relation>(&self, target: Entity) -> &[Entity] {
        match self.components.index_of::<R>() {
            Some(component) => self.components.links(component).sources(target),
            None => &[],
        }
    }

    /// Whether [`World::insert`] would accept this component.
    pub(crate) fn check_insert<T: Component>(
        &self,
        entity: Entity,
        value: &T,
    ) -> Result<(), EcsError> {
        if !self.entities.is_alive(entity) {
            return Err(EcsError::DeadEntity(entity));
        }
        match (T::RELATION, self.components.index_of::<T>()) {
            (Some(rule), Some(component)) => {
                self.check_link(component, entity, (rule.target)(value))
            }
            // The first relation of its kind cannot close a cycle.
            (Some(rule), None) if !self.entities.is_alive((rule.target)(value)) => {
                Err(EcsError::DeadTarget((rule.target)(value)))
            }
            _ => Ok(()),
        }
    }

    fn check_link(&self, component: usize, source: Entity, target: Entity) -> Result<(), EcsError> {
        if !self.entities.is_alive(target) {
            return Err(EcsError::DeadTarget(target));
        }
        let owns = self.components.relation(component) == Some(OnTargetDespawn::Despawn);
        if owns && self.components.links(component).would_loop(source, target) {
            return Err(EcsError::RelationCycle {
                source_entity: source,
                target,
            });
        }
        Ok(())
    }

    /// Makes the links of a relation again after its storage was rebuilt. Sources
    /// keep their order.
    fn restore_links(&mut self, component: usize) {
        let old = std::mem::take(self.components.links_mut(component));
        if self.components.relation(component).is_none() {
            return;
        }
        let column = self.components.column_mut(component);
        let rows: Vec<_> = (0..column.len()).map(|row| column.entity_at(row)).collect();
        // Cycles are looked for once at the end, since most links are the same.
        for source in old.into_sources().chain(rows.iter().copied()) {
            let Some(target) = self.components.column_mut(component).target_of(source) else {
                continue;
            };
            if self.entities.is_alive(target) {
                self.components.links_mut(component).link(source, target);
            } else {
                self.remove_untyped(component, source);
            }
        }
        if self.components.relation(component) == Some(OnTargetDespawn::Despawn) {
            for source in self.components.links(component).loops(&rows) {
                self.remove_untyped(component, source);
            }
        }
    }
}

/// Queries.
impl World {
    /// Every component counts as changed. Use [`World::query_since`] to only
    /// get recent changes.
    pub fn query<D: QueryData>(&self) -> Query<'_, D> {
        self.query_since(Moment::default())
    }

    /// The moment is one of this world, or everything counts as changed.
    pub fn query_since<D: QueryData>(&self, moment: Moment) -> Query<'_, D> {
        let ticks = Ticks {
            last_run: self.tick_of(moment),
            this_run: self.next_tick(),
        };
        Query::new(self, ticks)
    }

    /// Now, to give to [`World::query_since`] later on. A query that is open to write dates
    /// its changes from when it was created.
    pub fn moment(&self) -> Moment {
        Moment {
            world: Some(self.id),
            tick: self.next_tick(),
        }
    }

    /// Whether the moment is one of this world.
    pub fn knows(&self, moment: Moment) -> bool {
        moment.world == Some(self.id)
    }

    /// Whether queries stopped seeing the component of some entity since then: it was
    /// removed or disabled, or its entity is gone or [`Inactive`](crate::Inactive).
    pub fn lost_since<T: Component>(&self, moment: Moment) -> bool {
        self.lost_after::<T>(self.tick_of(moment))
    }

    pub(crate) fn lost_after<T: Component>(&self, tick: Tick) -> bool {
        let column = self.components.borrow::<T>();
        column.is_some_and(|column| column.last_loss() > tick)
    }

    fn tick_of(&self, moment: Moment) -> Tick {
        match self.knows(moment) {
            true => moment.tick,
            false => Tick::ZERO,
        }
    }

    pub(crate) fn next_tick(&self) -> Tick {
        Tick(self.tick.fetch_add(1, Ordering::Relaxed) + 1)
    }

    pub(crate) fn advance_tick(&mut self) -> Tick {
        *self.tick.get_mut() += 1;
        Tick(*self.tick.get_mut())
    }
}

/// Resources.
impl World {
    /// Returns the value it replaces, if any. Panics if the world is closed and
    /// the resource was not declared.
    pub fn insert_resource<R: Resource>(&mut self, resource: R) -> Option<R> {
        self.resources.insert(resource)
    }

    pub fn remove_resource<R: Resource>(&mut self) -> Option<R> {
        self.resources.remove()
    }

    pub fn has_resource(&self, id: &str) -> bool {
        self.resources.contains(id)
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

    /// Changes to apply at the next flush.
    pub fn deferred(&mut self) -> Deferred<'_> {
        Deferred::new(&self.entities, &mut self.pending)
    }

    /// Drops the changes and the events that are still waiting.
    pub(crate) fn forget_changes(&mut self) {
        std::mem::take(&mut self.pending).discard(self);
        for (_, mut queue) in std::mem::take(&mut self.callback_changes) {
            queue.discard(self);
        }
        self.clear_events();
    }

    fn apply_pending(&mut self) {
        let mut pending = std::mem::take(&mut self.pending);
        if let Err(message) = pending.apply(self) {
            self.fail(None, message);
        }
        for (id, mut queue) in std::mem::take(&mut self.callback_changes) {
            if let Err(message) = queue.apply(self) {
                self.fail(Some(id), message);
            }
        }
    }

    fn dispatch_events(&mut self) {
        let mut calls = Vec::new();
        self.events.dispatch(|id, callback| {
            calls.push(CallbackRun::new(id, |queue| callback(self, queue)));
        });
        self.events.mark_dispatched();
        self.finish_calls(calls);
    }

    fn notify(&mut self, component: usize, entity: Entity, moment: Lifecycle) {
        if !self.components.is_observed(component) {
            return;
        }
        let calls = self
            .components
            .observers(component, moment)
            .map(|observer| {
                CallbackRun::new(observer.id, |queue| {
                    (observer.callback)(self, entity, queue);
                })
            })
            .collect();
        self.finish_calls(calls);
    }

    /// Keeps the changes of the callbacks that went well, drops the others.
    fn finish_calls(&mut self, calls: Vec<CallbackRun>) {
        for mut call in calls {
            match call.result {
                Ok(()) if call.queue.is_empty() => {}
                Ok(()) => self.callback_changes.push((call.id, call.queue)),
                Err(message) => {
                    call.queue.discard(self);
                    self.fail(Some(call.id), message);
                }
            }
        }
    }

    fn fail(&mut self, id: Option<SubscriptionId>, message: String) {
        if let Some(id) = id {
            self.unsubscribe(id);
        }
        self.failures.push(CallbackFailure { id, message });
    }

    /// What a plugin adds while it runs would outlive it.
    fn check_open(&self) {
        assert!(
            !self.components.closed,
            "callbacks and groups must be declared by the plugin, not added while it runs"
        );
    }

    fn new_subscription(&mut self) -> SubscriptionId {
        self.next_subscription += 1;
        SubscriptionId(self.next_subscription)
    }
}

pub(crate) fn invalid_value(id: &str, message: String) -> EcsError {
    EcsError::InvalidValue {
        id: id.to_owned(),
        message,
    }
}

/// Outcome of a call to a subscriber or an observer.
struct CallbackRun {
    id: SubscriptionId,
    queue: DeferredQueue,
    result: Result<(), String>,
}

impl CallbackRun {
    fn new(id: SubscriptionId, call: impl FnOnce(&mut DeferredQueue)) -> Self {
        let mut queue = DeferredQueue::default();
        let result = catch_panic(|| call(&mut queue));
        Self { id, queue, result }
    }
}
