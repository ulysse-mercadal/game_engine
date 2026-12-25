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
    fn give(&self, world: &mut World, entity: Entity);
}

impl<C: Component + PartialReflect + Clone> Give for C {
    fn reflect(&self) -> &dyn PartialReflect {
        self
    }

    fn give(&self, world: &mut World, entity: Entity) {
        // The plugin of the component may be off. The object then goes without it.
        _ = world.insert(entity, self.clone());
    }
}

impl ImportedComponent {
    pub fn new(component: impl Component + PartialReflect + Clone) -> Self {
        fn id<C: Component>(_: &C) -> &'static str {
            C::ID
        }
        Self {
            id: id(&component),
            value: Arc::new(component),
        }
    }

    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn reflect(&self) -> &dyn PartialReflect {
        self.value.reflect()
    }

    /// Replaces the one that the entity has.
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
    pub fn new<A: Asset + Clone>(name: impl Into<String>, asset: A) -> Self {
        Self {
            name: name.into(),
            kind: A::KIND,
            add: Arc::new(move |assets, name| assets.insert(name, asset.clone())),
        }
    }

    pub fn insert(self, assets: &mut Assets) {
        (self.add)(assets, self.name);
    }
}

impl Debug for ImportedAsset {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {:?}", self.kind, self.name)
    }
}
