use crate::component::Component;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::world::World;

/// One component or a tuple of them, inserted together.
pub trait Bundle: Send + Sync + 'static {
    /// Finds what would stop `insert` halfway, such as a relation to a dead entity.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the entity.
    /// * `entity` - The entity that receives them.
    ///
    /// # Errors
    ///
    /// Fails if one of the components cannot be inserted.
    fn check(&self, world: &World, entity: Entity) -> Result<(), EcsError>;

    /// Adds the components to an entity, or replaces them.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the entity.
    /// * `entity` - The entity that receives them.
    ///
    /// # Errors
    ///
    /// Fails if one of the components cannot be inserted. The ones before it are then
    /// there, unless [`Bundle::check`] was called first.
    fn insert(self, world: &mut World, entity: Entity) -> Result<(), EcsError>;
}

impl<T: Component> Bundle for T {
    fn check(&self, world: &World, entity: Entity) -> Result<(), EcsError> {
        world.check_insert(entity, self)
    }

    fn insert(self, world: &mut World, entity: Entity) -> Result<(), EcsError> {
        world.insert(entity, self).map(|_| ())
    }
}

macro_rules! impl_bundle {
    ($($name:ident),*) => {
        impl<$($name: Bundle),*> Bundle for ($($name,)*) {
            #[allow(non_snake_case, unused_variables)]
            fn check(&self, world: &World, entity: Entity) -> Result<(), EcsError> {
                let ($($name,)*) = self;
                $($name.check(world, entity)?;)*
                Ok(())
            }

            #[allow(non_snake_case, unused_variables)]
            fn insert(self, world: &mut World, entity: Entity) -> Result<(), EcsError> {
                let ($($name,)*) = self;
                $($name.insert(world, entity)?;)*
                Ok(())
            }
        }
    };
}

impl_bundle!();
impl_bundle!(A);
impl_bundle!(A, B);
impl_bundle!(A, B, C);
impl_bundle!(A, B, C, D);
impl_bundle!(A, B, C, D, E);
impl_bundle!(A, B, C, D, E, F);
impl_bundle!(A, B, C, D, E, F, G);
impl_bundle!(A, B, C, D, E, F, G, H);
