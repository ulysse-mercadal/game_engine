use crate::access::Access;
use crate::component::Component;
use crate::deferred::{Deferred, DeferredQueue};
use crate::entity::Entity;
use crate::event::{Event, EventCursors};
use crate::query::{Query, QueryData};
use crate::relation::Relation;
use crate::resource::Resource;
use crate::schedule::Time;
use crate::tick::Ticks;
use crate::world::World;
use atomic_refcell::{AtomicRef, AtomicRefMut};

/// Logic that runs every frame on the entities it is interested in.
pub trait System: Send + Sync {
    /// Unique name, used to order systems and to report timings and errors.
    fn name(&self) -> &str;

    /// Everything `run` reads and writes. It is only asked once.
    fn access(&self) -> Access;

    /// Runs the system once.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the system can use.
    fn run(&mut self, ctx: &mut SystemContext<'_>);
}

/// The world as seen by a running system, limited to its declared access.
pub struct SystemContext<'w> {
    pub(crate) world: &'w World,
    pub(crate) access: &'w Access,
    pub(crate) queue: &'w mut DeferredQueue,
    pub(crate) cursors: &'w mut EventCursors,
    pub(crate) ticks: Ticks,
    pub(crate) time: Time,
}

impl<'w> SystemContext<'w> {
    /// The time that this system sees.
    pub fn time(&self) -> Time {
        self.time
    }

    /// Panics if the system did not declare this query in its access.
    pub fn query<D: QueryData>(&self) -> Query<'w, D> {
        self.check(Access::new().query::<D>());
        Query::new(self.world, self.ticks)
    }

    /// Whether queries stopped seeing the component of some entity since the last run,
    /// see [`World::lost_since`].
    ///
    /// # Panics
    ///
    /// Panics if the system did not declare a query that reads it.
    pub fn lost<T: Component>(&self) -> bool {
        self.check(Access::new().query::<&T>());
        self.world.lost_after::<T>(self.ticks.last_run)
    }

    /// The entities for which [`lost`](Self::lost) is true, see [`World::losses_since`].
    ///
    /// # Panics
    ///
    /// Panics if the system did not declare a query that reads it.
    pub fn losses<T: Component>(&self) -> Option<Vec<Entity>> {
        self.check(Access::new().query::<&T>());
        self.world.losses_after::<T>(self.ticks.last_run)
    }

    /// See [`World::sources`]. Systems ask for each entity, so the message of the error, which is
    /// slow to prepare, is only made when there is one.
    ///
    /// # Arguments
    ///
    /// * `target` - The entity that the relation points to.
    ///
    /// # Panics
    ///
    /// Panics if the system did not declare a query that reads this relation.
    pub fn sources<R: Relation>(&self, target: Entity) -> &'w [Entity] {
        if !self.access.has_component::<R>() {
            self.check(Access::new().query::<&R>());
        }
        self.world.sources::<R>(target)
    }

    /// Panics if the system did not declare this resource in its access.
    pub fn resource<R: Resource>(&self) -> Option<AtomicRef<'w, R>> {
        self.check(Access::new().read_resource::<R>());
        self.world.resource()
    }

    /// Panics if the system did not declare this resource as written.
    pub fn resource_mut<R: Resource>(&self) -> Option<AtomicRefMut<'w, R>> {
        self.check(Access::new().write_resource::<R>());
        self.world.resource_mut()
    }

    /// Events this system has not read yet. They need no declared access, since
    /// queues only change between systems.
    pub fn events<E: Event>(&mut self) -> &'w [E] {
        self.world.events.read(self.cursors)
    }

    /// Sends an event. Other systems can read it from the next phase on.
    ///
    /// # Arguments
    ///
    /// * `event` - The event.
    pub fn emit<E: Event>(&mut self, event: E) {
        self.deferred().emit(event);
    }

    /// Changes applied at the end of the phase.
    pub fn deferred(&mut self) -> Deferred<'_> {
        Deferred::new(&self.world.entities, self.queue)
    }

    /// Stops a system that uses something it did not declare.
    ///
    /// # Arguments
    ///
    /// * `requested` - What it wants to use.
    ///
    /// # Panics
    ///
    /// Panics if the access of the system does not cover it.
    fn check(&self, requested: Access) {
        if let Some(missing) = self.access.first_missing(&requested) {
            panic!("undeclared access: the system {missing}");
        }
    }
}

/// System made of a closure.
pub struct FnSystem<F> {
    name: String,
    access: Access,
    run: F,
}

impl<F: FnMut(&mut SystemContext<'_>) + Send + Sync> FnSystem<F> {
    /// Makes a system from a function.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the system.
    /// * `access` - What the function reads and writes.
    /// * `run` - The function.
    pub fn new(name: impl Into<String>, access: Access, run: F) -> Self {
        Self {
            name: name.into(),
            access,
            run,
        }
    }
}

impl<F: FnMut(&mut SystemContext<'_>) + Send + Sync> System for FnSystem<F> {
    fn name(&self) -> &str {
        &self.name
    }

    fn access(&self) -> Access {
        self.access.clone()
    }

    fn run(&mut self, ctx: &mut SystemContext<'_>) {
        (self.run)(ctx);
    }
}
