//! The calls that run a world, kept away from those who only use one.

use super::{CallbackFailure, ComponentStats, MAX_FLUSH_ROUNDS, World};
use crate::component::{Component, ComponentDescriptor};
use crate::components::PreparedComponents;
use crate::deferred::Deferred;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::event::{Event, SubscriptionId};
use crate::groups::{ComponentSet, GroupId};
use crate::observer::{Lifecycle, Observer};
use crate::panic::catch_panic;
use crate::snapshot::Snapshot;

/// What only the owner of a world may do: load plugins, run frames, go back in time.
///
/// Plugins do not see it. They declare what they need to the engine, which can then take
/// it back when they change.
pub trait Host {
    /// Inserting a component registers it too. Registering early gives a clear
    /// error when two plugins disagree on a component.
    ///
    /// # Errors
    ///
    /// Fails if it clashes with a known component, if its definition changed, or if it
    /// is not known yet and the world is closed.
    fn register<T: Component>(&mut self) -> Result<(), EcsError>;

    /// The same as [`Host::register`], for a component whose type is not known.
    ///
    /// # Arguments
    ///
    /// * `descriptor` - The component.
    ///
    /// # Errors
    ///
    /// Fails if it clashes with a known component, if its definition changed, or if it
    /// is not known yet and the world is closed.
    fn register_descriptor(&mut self, descriptor: ComponentDescriptor) -> Result<(), EcsError>;

    /// Rebuilds the storage of these components to match new definitions, for a
    /// plugin reload. Data goes through [`Component::migrate`] when the version
    /// changed. Nothing changes until [`Host::commit_components`].
    ///
    /// # Arguments
    ///
    /// * `descriptors` - The new definitions.
    ///
    /// # Errors
    ///
    /// Fails if a definition clashes with another one, if a component cannot be saved, or if
    /// the data does not fit in the new definition.
    fn prepare_components(
        &mut self,
        descriptors: &[ComponentDescriptor],
    ) -> Result<PreparedComponents, EcsError>;

    /// Every rebuilt component counts as added. Do not change the world between
    /// the two calls, the changes would be lost.
    ///
    /// A relation is removed if its migration gave it a target it cannot have.
    ///
    /// # Arguments
    ///
    /// * `prepared` - What [`Host::prepare_components`] returned.
    fn commit_components(&mut self, prepared: PreparedComponents);

    /// Once closed, only registered components, declared resources and declared
    /// events can be used, and no callback or group can be added. The engine closes
    /// the world while plugins run, so that a missing declaration is an error right
    /// away and not at the next reload.
    ///
    /// # Arguments
    ///
    /// * `closed` - Whether the world is closed.
    fn set_closed(&mut self, closed: bool);

    /// Keeps these components in the same order in memory, which makes queries that
    /// read them together faster: `world.group::<(Position, Velocity)>()`.
    ///
    /// Attaching and detaching them gets a little slower. A component can only
    /// belong to one group. Queries give the same results, in another order.
    ///
    /// # Errors
    ///
    /// Fails if a component is there twice, belongs to another group, or cannot be
    /// registered.
    ///
    /// # Panics
    ///
    /// Panics if the world is closed.
    fn group<S: ComponentSet>(&mut self) -> Result<GroupId, EcsError>;

    /// Returns `false` if the group does not exist. A group asked for several times
    /// has to be removed as many times.
    ///
    /// # Arguments
    ///
    /// * `group` - The group.
    fn ungroup(&mut self, group: GroupId) -> bool;

    /// How many entities have each component, and how much memory they take.
    fn component_stats(&mut self) -> Vec<ComponentStats>;

    /// Respawns an entity under the exact handle it had before, for undo and
    /// scene loading.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    ///
    /// # Errors
    ///
    /// Fails if the handle is not valid, or if a living entity has the same index.
    fn restore(&mut self, entity: Entity) -> Result<(), EcsError>;

    /// Makes sure that [`Host::restore`] works whatever happens after an entity is
    /// despawned. Its index is never used again for another one, which costs a few
    /// bytes.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn keep_handle(&mut self, entity: Entity);

    /// Lets a closed world accept this resource, until
    /// [`Host::remove_resource_by_id`] is called.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the resource.
    fn declare_resource(&mut self, id: &'static str);

    /// For a plugin loader, which must remove the resources of a plugin before it swaps
    /// it. Returns whether the resource was there.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the resource.
    fn remove_resource_by_id(&mut self, id: &str) -> bool;

    /// Lets a closed world accept this event.
    ///
    /// # Panics
    ///
    /// Panics if the event has subscribers built against another version of it, or if
    /// the world is closed and the event was not declared for this version.
    fn declare_event<E: Event>(&mut self);

    /// Calls `callback` for each event of this type, at the next flush.
    ///
    /// # Arguments
    ///
    /// * `callback` - The function. It queues its changes to the world.
    ///
    /// # Panics
    ///
    /// Panics if the world is closed, or if the event has subscribers built against
    /// another version of it.
    fn subscribe<E: Event>(
        &mut self,
        callback: impl Fn(&World, &E, &mut Deferred<'_>) + Send + Sync + 'static,
    ) -> SubscriptionId;

    /// Calls `callback` at a moment of the life of a component: when it is attached,
    /// removed, enabled or disabled.
    ///
    /// # Arguments
    ///
    /// * `moment` - What to wait for.
    /// * `callback` - The function. It queues its changes to the world.
    ///
    /// # Errors
    ///
    /// Fails if the component cannot be registered.
    ///
    /// # Panics
    ///
    /// Panics if the world is closed.
    fn observe<T: Component>(
        &mut self,
        moment: Lifecycle,
        callback: impl Fn(&World, Entity, &mut Deferred<'_>) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, EcsError>;

    /// Removes a subscriber or an observer, and returns whether it was there. A panic
    /// in the destructor of the callback is ignored.
    ///
    /// # Arguments
    ///
    /// * `id` - What identifies it.
    fn unsubscribe(&mut self, id: SubscriptionId) -> bool;

    /// Applies deferred changes and gives waiting events to their subscribers.
    fn flush(&mut self);

    /// Starts a new event frame and drops the events of the frame before last.
    fn advance_events(&mut self);

    /// Drops every event, read or not. Subscribers are kept.
    ///
    /// A plugin loader must call this before it swaps a plugin, after a flush:
    /// queued events may be of a type that just changed.
    fn clear_events(&mut self);

    /// Callbacks that failed since the last call. They no longer run.
    fn take_failures(&mut self) -> Vec<CallbackFailure>;

    /// Copies every entity and prefab, to come back to them with [`Host::go_back`].
    ///
    /// Resources are not copied. Fields that are not saved get their default value.
    ///
    /// # Errors
    ///
    /// Fails if a component cannot be saved.
    fn snapshot(&mut self) -> Result<Snapshot, EcsError>;

    /// Replaces every entity with those of the snapshot, under the handles they had. Their
    /// components count as added, but what callbacks want to do about it is dropped: the
    /// snapshot already has the result.
    ///
    /// A component that changed since, and cannot take its old value, is left out. Returns
    /// why.
    ///
    /// # Arguments
    ///
    /// * `snapshot` - The snapshot.
    fn go_back(&mut self, snapshot: Snapshot) -> Vec<EcsError>;
}

impl Host for World {
    fn register<T: Component>(&mut self) -> Result<(), EcsError> {
        self.register_descriptor(ComponentDescriptor::of::<T>())
    }

    fn register_descriptor(&mut self, descriptor: ComponentDescriptor) -> Result<(), EcsError> {
        self.components.register(descriptor).map(|_| ())
    }

    fn prepare_components(
        &mut self,
        descriptors: &[ComponentDescriptor],
    ) -> Result<PreparedComponents, EcsError> {
        let tick = self.advance_tick();
        self.components.prepare(descriptors, tick)
    }

    fn commit_components(&mut self, prepared: PreparedComponents) {
        let replaced = self.components.commit(prepared);
        for (component, _) in &replaced {
            self.restore_links(*component);
            self.restore_activity(*component);
        }
        let renamed = replaced
            .into_iter()
            .map(|(component, old)| (old, self.components.id_of(component)))
            .filter(|(old, new)| old != new);
        let renamed = renamed.collect();
        for prefab in self.prefabs.values_mut() {
            prefab.rename_components(&renamed);
        }
    }

    fn set_closed(&mut self, closed: bool) {
        self.components.closed = closed;
        self.events.closed = closed;
        self.resources.closed = closed;
    }

    fn group<S: ComponentSet>(&mut self) -> Result<GroupId, EcsError> {
        self.check_open();
        self.components.add_group(&S::descriptors())
    }

    fn ungroup(&mut self, group: GroupId) -> bool {
        self.components.remove_group(group)
    }

    fn component_stats(&mut self) -> Vec<ComponentStats> {
        self.components.stats()
    }

    fn restore(&mut self, entity: Entity) -> Result<(), EcsError> {
        self.entities.restore(entity)
    }

    fn keep_handle(&mut self, entity: Entity) {
        self.entities.keep(entity);
    }

    fn declare_resource(&mut self, id: &'static str) {
        self.resources.declare(id);
    }

    fn remove_resource_by_id(&mut self, id: &str) -> bool {
        self.resources.remove_by_id(id)
    }

    fn declare_event<E: Event>(&mut self) {
        self.events.declare::<E>();
    }

    fn subscribe<E: Event>(
        &mut self,
        callback: impl Fn(&World, &E, &mut Deferred<'_>) + Send + Sync + 'static,
    ) -> SubscriptionId {
        self.check_open();
        let id = self.new_subscription();
        self.events.subscribe(id, move |world, event, queue| {
            callback(world, event, &mut Deferred::new(&world.entities, queue));
        });
        id
    }

    fn observe<T: Component>(
        &mut self,
        moment: Lifecycle,
        callback: impl Fn(&World, Entity, &mut Deferred<'_>) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, EcsError> {
        self.check_open();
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

    fn unsubscribe(&mut self, id: SubscriptionId) -> bool {
        catch_panic(|| self.events.unsubscribe(id) || self.components.remove_observer(id))
            .unwrap_or(true)
    }

    fn flush(&mut self) {
        self.entities.flush();
        for _ in 0..MAX_FLUSH_ROUNDS {
            self.dispatch_events();
            if self.pending.is_empty() && self.callback_changes.is_empty() {
                return;
            }
            self.apply_pending();
        }
    }

    fn advance_events(&mut self) {
        self.events.advance();
    }

    fn clear_events(&mut self) {
        self.events.clear();
        self.pending.clear_events();
        for (_, queue) in &mut self.callback_changes {
            queue.clear_events();
        }
    }

    fn take_failures(&mut self) -> Vec<CallbackFailure> {
        std::mem::take(&mut self.failures)
    }

    fn snapshot(&mut self) -> Result<Snapshot, EcsError> {
        Snapshot::take(self)
    }

    fn go_back(&mut self, snapshot: Snapshot) -> Vec<EcsError> {
        snapshot.put_back(self)
    }
}
