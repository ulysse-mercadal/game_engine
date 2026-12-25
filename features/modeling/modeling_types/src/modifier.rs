use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::LogicRegistrar;
use engine_api::ecs::{Changed, Component, Entity, Moment, World};
use glam::Affine3A;
use scene_types::GlobalTransform;
use std::any::Any;
use std::collections::HashMap;
use std::marker::PhantomData;

engine_api::extension_point! {
    /// The modifiers that an object can have. Add one with [`provide_modifier`].
    pub Modifiers("modeling.modifiers"): dyn ModifierKind
}

/// Changes the mesh that is drawn for an object, without touching the one that is edited.
///
/// It is a component with its settings, on a child of the object that also has a
/// [`StackedModifier`]. The editor shows its fields like those of any component.
pub trait Modifier: Component + Clone + PartialEq + Default {
    /// Other objects whose place matters. It can only use those in [`Modifier::apply`].
    fn objects(&self) -> Vec<Entity> {
        Vec::new()
    }

    /// It is called on another thread.
    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError>;
}

/// Why a modifier leaves the mesh as it is, for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ModifierError(String);

impl ModifierError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// For a result with more than [`LARGEST`](edit_mesh_types::LARGEST) elements.
    pub fn too_large() -> Self {
        Self::new("the result would be too large")
    }
}

/// Where other objects are, from the one that has the modifier.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places(HashMap<Entity, Affine3A>);

impl Places {
    /// `object` is the one that has the modifier. Those that are gone have no place.
    pub fn new(world: &World, object: Entity, others: &[Entity]) -> Self {
        let place = |entity| Some(world.get::<GlobalTransform>(entity)?.affine);
        let from_world = place(object).unwrap_or_default().inverse();
        let found = others
            .iter()
            .filter_map(|other| Some((*other, from_world * place(*other)?)));
        Self(found.filter(|(_, place)| place.is_finite()).collect())
    }

    pub fn get(&self, object: Entity) -> Option<Affine3A> {
        self.0.get(&object).copied()
    }

    #[must_use]
    pub fn with(mut self, object: Entity, place: Affine3A) -> Self {
        self.0.insert(object, place);
        self
    }
}

/// Makes the entity a modifier of its parent, along with the component that has the settings.
/// Disabling that component skips the modifier.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(id = "modeling.stacked", always_active)]
pub struct StackedModifier {
    /// The lowest one is applied first.
    pub order: i32,
}

/// Any [`Modifier`], without knowing its type.
pub trait ModifierKind: Send + Sync {
    /// Id of the component that has its settings.
    fn component(&self) -> &'static str;

    /// `None` if the entity does not have this modifier, or if it is disabled.
    fn settings(&self, world: &World, entity: Entity) -> Option<Box<dyn ModifierSettings>>;

    /// Whether the settings of some entity changed since then.
    fn changed(&self, world: &World, since: Moment) -> bool;
}

/// What a [`Modifier`] has to do, as it was at some point.
pub trait ModifierSettings: Any + Send + Sync {
    fn is_same(&self, other: &dyn ModifierSettings) -> bool;

    /// See [`Modifier::objects`].
    fn objects(&self) -> Vec<Entity>;

    /// See [`Modifier::apply`].
    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError>;
}

impl<T: Modifier> ModifierSettings for T {
    fn is_same(&self, other: &dyn ModifierSettings) -> bool {
        let other: &dyn Any = other;
        other.downcast_ref::<T>() == Some(self)
    }

    fn objects(&self) -> Vec<Entity> {
        Modifier::objects(self)
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        Modifier::apply(self, mesh, places)
    }
}

struct Kind<T>(PhantomData<fn() -> T>);

impl<T: Modifier> ModifierKind for Kind<T> {
    fn component(&self) -> &'static str {
        T::ID
    }

    fn settings(&self, world: &World, entity: Entity) -> Option<Box<dyn ModifierSettings>> {
        if world.is_enabled::<T>(entity) != Some(true) {
            return None;
        }
        Some(Box::new(world.get::<T>(entity)?.clone()))
    }

    fn changed(&self, world: &World, since: Moment) -> bool {
        let changed = world.query_since::<(Entity, Changed<T>)>(since);
        changed.iter().next().is_some() || world.lost_since::<T>(since)
    }
}

/// Everything that a plugin has to declare to bring a modifier.
pub fn provide_modifier<T: Modifier>(registrar: &mut LogicRegistrar) {
    registrar.component::<T>();
    registrar.provide::<Modifiers>(Box::new(Kind::<T>(PhantomData)));
}
