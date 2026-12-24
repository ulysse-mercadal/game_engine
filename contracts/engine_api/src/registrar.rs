use crate::extension::{ExtensionPoint, Extensions};
use crate::plugin::LogicPlugin;
use ecs::{
    Component, ComponentDescriptor, Deferred, EcsError, Entity, Event, Lifecycle, Phase, Resource,
    Schema, SubscriptionId, SystemConfig, World,
};
use std::any::type_name;

type Subscribe = Box<dyn FnOnce(&mut World) -> Result<SubscriptionId, EcsError>>;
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
    pub systems: Vec<(Phase, SystemConfig)>,
    pub callbacks: Vec<Subscribe>,
    pub extensions: Vec<Provide>,
}

/// Version of a type that the plugin was built against. Plugins that use the same
/// one must agree on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    pub kind: DefinitionKind,
    pub name: &'static str,
    pub schema: Schema,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DefinitionKind {
    Component,
    Resource,
    Event,
    ExtensionPoint,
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
        self.define(DefinitionKind::Component, T::ID, T::SCHEMA);
        let descriptor = ComponentDescriptor::of::<T>();
        let known = &mut self.registration.components;
        let is_known = known
            .iter()
            .any(|known| known.id == descriptor.id && known.describes::<T>());
        if !is_known {
            known.push(descriptor);
        }
    }

    /// The resource lives as long as the plugin, and goes back to this value
    /// when the plugin is reloaded. Data to keep belongs in components.
    pub fn resource<R: Resource>(&mut self, value: R) {
        self.own_resource::<R>(|world| {
            world.insert_resource(value);
        });
    }

    /// Declares a resource that the plugin inserts later, while it runs. It is
    /// removed along with the plugin.
    pub fn late_resource<R: Resource>(&mut self) {
        self.own_resource::<R>(|_| {});
    }

    /// Declares a resource that belongs to another plugin.
    pub fn shared_resource<R: Resource>(&mut self) {
        self.define(DefinitionKind::Resource, R::ID, R::SCHEMA);
    }

    /// Declares an event that the plugin sends or reads.
    pub fn event<E: Event>(&mut self) {
        self.define(DefinitionKind::Event, type_name::<E>(), E::SCHEMA);
    }

    /// Declares an extension point that the plugin reads, usually its own.
    pub fn extension_point<P: ExtensionPoint>(&mut self) {
        self.define(DefinitionKind::ExtensionPoint, P::ID, P::SCHEMA);
    }

    pub fn system(&mut self, phase: Phase, system: impl Into<SystemConfig>) {
        self.registration.systems.push((phase, system.into()));
    }

    /// See [`World::subscribe`]. This also declares the event.
    pub fn subscribe<E: Event>(
        &mut self,
        callback: impl Fn(&World, &E, &mut Deferred<'_>) + Send + Sync + 'static,
    ) {
        self.event::<E>();
        let subscribe: Subscribe = Box::new(|world| Ok(world.subscribe(callback)));
        self.registration.callbacks.push(subscribe);
    }

    /// See [`World::observe`]. This also declares the component.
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
    pub fn provide<P: ExtensionPoint>(&mut self, item: Box<P::Item>) {
        self.extension_point::<P>();
        let provide: Provide = Box::new(|extensions, plugin| {
            extensions.provide::<P>(plugin, item);
        });
        self.registration.extensions.push(provide);
    }

    fn own_resource<R: Resource>(&mut self, insert: impl FnOnce(&mut World) + 'static) {
        self.shared_resource::<R>();
        self.registration.resources.push(ResourceSetup {
            id: R::ID,
            insert: Box::new(insert),
        });
    }

    fn define(&mut self, kind: DefinitionKind, name: &'static str, schema: Schema) {
        let definition = Definition { kind, name, schema };
        if !self.registration.definitions.contains(&definition) {
            self.registration.definitions.push(definition);
        }
    }
}

impl Registration {
    pub fn of(plugin: &dyn LogicPlugin) -> Self {
        let mut registrar = LogicRegistrar::default();
        plugin.register(&mut registrar);
        registrar.registration
    }
}
