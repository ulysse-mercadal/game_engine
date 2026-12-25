use crate::extension::{ExtensionPoint, Extensions};
use crate::plugin::LogicPlugin;
use ecs::{
    Component, ComponentDescriptor, ComponentSet, Deferred, Definition, EcsError, Entity, Event,
    GroupId, Host, Lifecycle, Phase, Resource, SubscriptionId, SystemConfig, World,
};

type Subscribe = Box<dyn FnOnce(&mut World) -> Result<SubscriptionId, EcsError>>;
type DeclareEvent = Box<dyn FnOnce(&mut World)>;
/// Can be called again if the group was refused.
pub type AddGroup = fn(&mut World) -> Result<GroupId, EcsError>;
pub type Reset = Box<dyn Fn(&mut World) + Send + Sync>;
type Provide = Box<dyn FnOnce(&mut Extensions, &'static str)>;

/// Collects what a plugin brings to the engine. Nothing is applied until the
/// engine has checked all of it.
#[derive(Default)]
pub struct LogicRegistrar {
    registration: Registration,
}

/// Content of a [`LogicRegistrar`], for the engine.
#[derive(Default)]
pub struct Registration {
    /// Everything the plugin may share with others.
    pub definitions: Vec<Definition>,
    pub components: Vec<ComponentDescriptor>,
    pub resources: Vec<ResourceSetup>,
    /// See [`LogicRegistrar::game_resource`].
    pub resets: Vec<Reset>,
    pub events: Vec<DeclareEvent>,
    pub groups: Vec<AddGroup>,
    pub systems: Vec<(Phase, SystemConfig)>,
    pub callbacks: Vec<Subscribe>,
    pub extensions: Vec<Provide>,
}

pub struct ResourceSetup {
    pub id: &'static str,
    pub insert: Box<dyn FnOnce(&mut World)>,
}

/// Everything a plugin uses must be declared here, whether it comes from its own
/// crate or from a `_types` one. The engine then refuses plugins that were built
/// against different versions of it.
impl LogicRegistrar {
    /// Adding a component that is not declared is an error.
    pub fn component<T: Component>(&mut self) {
        self.add_component(ComponentDescriptor::of::<T>());
    }

    /// Asks to keep these components in the same order in memory, which makes queries that
    /// read them together faster. This also declares them.
    ///
    /// Attaching and detaching them gets a little slower. If another plugin already grouped one of them
    /// differently, this group waits until that plugin is gone.
    pub fn group<S: ComponentSet>(&mut self) {
        for descriptor in S::descriptors() {
            self.add_component(descriptor);
        }
        self.registration.groups.push(World::group::<S>);
    }

    /// The resource lives as long as the plugin, and goes back to this value
    /// when the plugin is reloaded. Data to keep belongs in components.
    ///
    /// # Arguments
    ///
    /// * `value` - The first value.
    pub fn resource<R: Resource>(&mut self, value: R) {
        self.own_resource::<R>(|world| {
            world.insert_resource(value);
        });
    }

    /// A resource that belongs to the game, such as the score. It goes back to this value
    /// each time a game starts or stops, see [`LogicRegistrar::resource`] for the rest.
    ///
    /// # Arguments
    ///
    /// * `value` - The first value.
    pub fn game_resource<R: Resource + Clone>(&mut self, value: R) {
        let first = value.clone();
        self.registration.resets.push(Box::new(move |world| {
            world.insert_resource(first.clone());
        }));
        self.resource(value);
    }

    /// Declares a resource that the plugin inserts later, while it runs. It is
    /// removed along with the plugin.
    pub fn late_resource<R: Resource>(&mut self) {
        self.own_resource::<R>(|_| {});
    }

    /// Declares a resource of another plugin that a callback uses. The access of a
    /// system already declares those it needs.
    pub fn shared_resource<R: Resource>(&mut self) {
        self.define(Definition::resource::<R>());
    }

    /// Declares an event that the plugin sends or reads. Using one that is not
    /// declared is an error.
    pub fn event<E: Event>(&mut self) {
        let declare: DeclareEvent = Box::new(World::declare_event::<E>);
        self.define(Definition::event::<E>());
        self.registration.events.push(declare);
    }

    /// Declares an extension point that the plugin reads, usually its own.
    pub fn extension_point<P: ExtensionPoint>(&mut self) {
        self.define(P::definition());
    }

    /// Adds a system, and declares what it reads and writes.
    ///
    /// # Arguments
    ///
    /// * `phase` - When it runs.
    /// * `system` - The system.
    ///
    /// # Panics
    ///
    /// Panics if a query in the access of the system uses a component twice, once to
    /// write it.
    pub fn system(&mut self, phase: Phase, system: impl Into<SystemConfig>) {
        let system = system.into();
        for definition in system.access().definitions() {
            self.define(*definition);
        }
        self.registration.systems.push((phase, system));
    }

    /// Calls `callback` for each event of this type, once the systems of the phase are done.
    /// This also declares the event.
    ///
    /// # Arguments
    ///
    /// * `callback` - The function. It queues its changes to the world.
    pub fn subscribe<E: Event>(
        &mut self,
        callback: impl Fn(&World, &E, &mut Deferred<'_>) + Send + Sync + 'static,
    ) {
        self.event::<E>();
        let subscribe: Subscribe = Box::new(|world| Ok(world.subscribe(callback)));
        self.registration.callbacks.push(subscribe);
    }

    /// Calls `callback` when a component is attached to an entity, detached, enabled or
    /// disabled, once the systems of the phase are done. This also declares the
    /// component.
    ///
    /// # Arguments
    ///
    /// * `moment` - What to wait for.
    /// * `callback` - The function. It queues its changes to the world.
    pub fn observe<T: Component>(
        &mut self,
        moment: Lifecycle,
        callback: impl Fn(&World, Entity, &mut Deferred<'_>) + Send + Sync + 'static,
    ) {
        self.component::<T>();
        let observe: Subscribe = Box::new(move |world| world.observe::<T>(moment, callback));
        self.registration.callbacks.push(observe);
    }

    /// Plugs an item into the extension point of another plugin, which should be
    /// a dependency in the manifest.
    ///
    /// # Arguments
    ///
    /// * `item` - The item.
    pub fn provide<P: ExtensionPoint>(&mut self, item: Box<P::Item>) {
        self.extension_point::<P>();
        let provide: Provide = Box::new(|extensions, plugin| {
            extensions.provide::<P>(plugin, item);
        });
        self.registration.extensions.push(provide);
    }

    /// Declares a component, once.
    ///
    /// # Arguments
    ///
    /// * `descriptor` - The component.
    fn add_component(&mut self, descriptor: ComponentDescriptor) {
        self.define(descriptor.definition());
        let known = &mut self.registration.components;
        let is_known = known
            .iter()
            .any(|known| known.id == descriptor.id && known.is_same_definition(&descriptor));
        if !is_known {
            known.push(descriptor);
        }
    }

    /// Declares a resource that lives as long as the plugin.
    ///
    /// # Arguments
    ///
    /// * `insert` - Adds it to the world.
    fn own_resource<R: Resource>(&mut self, insert: impl FnOnce(&mut World) + 'static) {
        self.shared_resource::<R>();
        self.registration.resources.push(ResourceSetup {
            id: R::ID,
            insert: Box::new(insert),
        });
    }

    /// Remembers a type that the plugin uses, once.
    ///
    /// # Arguments
    ///
    /// * `definition` - The version of the type.
    fn define(&mut self, definition: Definition) {
        if !self.registration.definitions.contains(&definition) {
            self.registration.definitions.push(definition);
        }
    }
}

impl Registration {
    /// Asks a plugin for everything that it brings.
    ///
    /// # Arguments
    ///
    /// * `plugin` - The plugin.
    pub fn of(plugin: &dyn LogicPlugin) -> Self {
        let mut registrar = LogicRegistrar::default();
        plugin.register(&mut registrar);
        registrar.registration
    }
}
