use crate::component::Component;
use crate::entity::Entity;
use crate::error::EcsError;
use crate::world::World;

/// One component or a tuple of them, inserted together.
pub trait Bundle: Send + Sync + 'static {
    fn insert(self, world: &mut World, entity: Entity) -> Result<(), EcsError>;
}

impl<T: Component> Bundle for T {
    fn insert(self, world: &mut World, entity: Entity) -> Result<(), EcsError> {
        world.insert(entity, self).map(|_| ())
    }
}

macro_rules! impl_bundle {
    ($($name:ident),*) => {
        impl<$($name: Bundle),*> Bundle for ($($name,)*) {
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
