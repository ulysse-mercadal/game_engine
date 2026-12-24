use crate::extension::{ExtensionPoint, Extensions};
use crate::plugin::LogicPlugin;
use ecs::{
    Component, ComponentDescriptor, Deferred, EcsError, Entity, Event, Lifecycle, Phase, Resource,
    SubscriptionId, SystemConfig, World,
};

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
    pub components: Vec<ComponentDescriptor>,
    pub resources: Vec<ResourceSetup>,
    pub systems: Vec<(Phase, SystemConfig)>,
    pub callbacks: Vec<Subscribe>,
    pub extensions: Vec<Provide>,
}

pub struct ResourceSetup {
    pub id: &'static str,
    pub insert: Box<dyn FnOnce(&mut World)>,
}

impl LogicRegistrar {
    pub fn component<T: Component>(&mut self) {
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
        self.registration.resources.push(ResourceSetup {
            id: R::ID,
            insert: Box::new(|world| {
                world.insert_resource(value);
            }),
        });
    }

    pub fn system(&mut self, phase: Phase, system: impl Into<SystemConfig>) {
        self.registration.systems.push((phase, system.into()));
    }

    /// See [`World::subscribe`].
    pub fn subscribe<E: Event>(
        &mut self,
        callback: impl Fn(&World, &E, &mut Deferred<'_>) + Send + Sync + 'static,
    ) {
        let subscribe: Subscribe = Box::new(|world| Ok(world.subscribe(callback)));
        self.registration.callbacks.push(subscribe);
    }

    /// See [`World::observe`]. This also registers the component.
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
        let provide: Provide = Box::new(|extensions, plugin| {
            extensions.provide::<P>(plugin, item);
        });
        self.registration.extensions.push(provide);
    }
}

impl Registration {
    pub fn of(plugin: &dyn LogicPlugin) -> Self {
        let mut registrar = LogicRegistrar::default();
        plugin.register(&mut registrar);
        registrar.registration
    }
}
