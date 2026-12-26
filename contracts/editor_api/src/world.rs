use bevy_reflect::PartialReflect;
use engine_api::ecs::{
    Component, ComponentDescriptor, Entity, Query, ReadOnlyQueryData, Relation, Resource, Value,
    World,
};
use std::ops::Deref;

/// The world, for reading only.
///
/// ```
/// # use editor_api::WorldView;
/// # use engine_api::ecs::ChildOf;
/// fn count(world: &WorldView) -> usize {
///     world.query::<&ChildOf>().iter().count()
/// }
/// ```
///
/// Asking to write does not compile:
///
/// ```compile_fail,E0277
/// # use editor_api::WorldView;
/// # use engine_api::ecs::ChildOf;
/// fn change(world: &WorldView) -> usize {
///     world.query::<&mut ChildOf>().iter().count()
/// }
/// ```
///
/// Reading a component, a resource or a relation whose type changed since the panel was
/// built is a panic. The editor then stops the panel until something is reloaded.
#[derive(Clone, Copy)]
pub struct WorldView<'a> {
    world: &'a World,
}

impl<'a> WorldView<'a> {
    /// Lets the panels read a world, without changing it.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    pub fn new(world: &'a World) -> Self {
        Self { world }
    }

    /// The world itself, for the functions that read one. Only commands can change it.
    pub fn world(&self) -> &'a World {
        self.world
    }

    /// Every entity.
    pub fn entities(&self) -> impl Iterator<Item = Entity> + 'a {
        self.world.entities()
    }

    /// Whether an entity is still there.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn is_alive(&self, entity: Entity) -> bool {
        self.world.is_alive(entity)
    }

    /// See [`World::is_active`].
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn is_active(&self, entity: Entity) -> bool {
        self.world.is_active(entity)
    }

    /// Goes through the entities that have some components, see [`World::query`].
    pub fn query<D: ReadOnlyQueryData>(&self) -> Query<'a, D> {
        self.world.query()
    }

    /// Reads a component, enabled or not.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn get<T: Component>(&self, entity: Entity) -> Option<impl Deref<Target = T> + use<'a, T>> {
        self.world.get::<T>(entity)
    }

    /// See [`World::sources`].
    ///
    /// # Arguments
    ///
    /// * `target` - The entity that they point to.
    pub fn sources<R: Relation>(&self, target: Entity) -> &'a [Entity] {
        self.world.sources::<R>(target)
    }

    /// Reads a resource. `None` if it is not there.
    pub fn resource<R: Resource>(&self) -> Option<impl Deref<Target = R> + use<'a, R>> {
        self.world.resource::<R>()
    }

    /// Every type of component that entities can have.
    pub fn components(&self) -> impl Iterator<Item = &'a ComponentDescriptor> + 'a {
        self.world.component_descriptors()
    }

    /// Everything known about a component, by id.
    ///
    /// # Arguments
    ///
    /// * `id` - Its id.
    pub fn component(&self, id: &str) -> Option<&'a ComponentDescriptor> {
        self.world.descriptor(id).ok()
    }

    /// Ids of the components of an entity, enabled or not.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn components_of(&self, entity: Entity) -> Vec<&'static str> {
        self.world.component_ids(entity)
    }

    /// Reads a component whose type is unknown.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `component` - The id of the component.
    pub fn value(&self, entity: Entity, component: &str) -> Option<Result<Value, String>> {
        self.world.value(entity, component)
    }

    /// Looks at a component whose type is unknown, without the copy that
    /// [`value`](Self::value) makes. See [`World::inspect_by_id`].
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `component` - The id of the component.
    /// * `look` - Gets the component.
    pub fn inspect(
        &self,
        entity: Entity,
        component: &str,
        look: impl FnMut(&dyn PartialReflect),
    ) -> bool {
        self.world.inspect_by_id(entity, component, look)
    }

    /// Whether a component is enabled. `None` if the entity does not have it.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `component` - The id of the component.
    pub fn is_enabled(&self, entity: Entity, component: &str) -> Option<bool> {
        self.world.is_enabled_by_id(entity, component)
    }
}
