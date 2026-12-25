use bevy_reflect::PartialReflect;
use engine_api::ecs::{Component, Entity, World};
use engine_api::{Asset, Assets};
use std::fmt::{Debug, Formatter};
use std::sync::Arc;

/// A component of any type, for an object of a model. The plugins that read files can then give
/// what the one that creates objects does not know.
#[derive(Clone)]
pub struct ImportedComponent {
    id: &'static str,
    value: Arc<dyn Give>,
}

trait Give: Send + Sync {
    fn reflect(&self) -> &dyn PartialReflect;

    /// Adds a copy of the component to an entity. If the plugin of the component is
    /// off, the object goes without it.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    /// * `entity` - The entity.
    fn give(&self, world: &mut World, entity: Entity);
}

impl<C: Component + PartialReflect + Clone> Give for C {
    fn reflect(&self) -> &dyn PartialReflect {
        self
    }

    fn give(&self, world: &mut World, entity: Entity) {
        _ = world.insert(entity, self.clone());
    }
}

impl ImportedComponent {
    /// A component for an object of the model.
    ///
    /// # Arguments
    ///
    /// * `component` - The component.
    pub fn new(component: impl Component + PartialReflect + Clone) -> Self {
        fn id<C: Component>(_: &C) -> &'static str {
            C::ID
        }
        Self {
            id: id(&component),
            value: Arc::new(component),
        }
    }

    /// Id of the component.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// The value of the component.
    pub fn reflect(&self) -> &dyn PartialReflect {
        self.value.reflect()
    }

    /// Adds a copy of the component to an entity, in place of the one it has, if any.
    /// If the plugin of the component is off or the entity is dead, nothing happens.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    /// * `entity` - The entity.
    pub fn insert(&self, world: &mut World, entity: Entity) {
        self.value.give(world, entity);
    }
}

impl Debug for ImportedComponent {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {:?}", self.id, self.reflect())
    }
}

impl PartialEq for ImportedComponent {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.reflect().reflect_partial_eq(other.reflect()) == Some(true)
    }
}

type AddAsset = dyn Fn(&mut Assets, String) + Send + Sync;

/// An asset of any type.
#[derive(Clone)]
pub struct ImportedAsset {
    pub name: String,
    kind: &'static str,
    add: Arc<AddAsset>,
}

impl ImportedAsset {
    /// An asset that only its importer knows.
    ///
    /// # Arguments
    ///
    /// * `name` - Its full name, from [`ImportedModel::name`](crate::ImportedModel::name).
    /// * `asset` - The asset.
    pub fn new<A: Asset + Clone>(name: impl Into<String>, asset: A) -> Self {
        Self {
            name: name.into(),
            kind: A::KIND,
            add: Arc::new(move |assets, name| assets.insert(name, asset.clone())),
        }
    }

    /// Adds the asset.
    ///
    /// # Arguments
    ///
    /// * `assets` - The assets of the engine.
    pub fn insert(self, assets: &mut Assets) {
        (self.add)(assets, self.name);
    }
}

impl Debug for ImportedAsset {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {:?}", self.kind, self.name)
    }
}
