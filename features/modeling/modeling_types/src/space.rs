use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::{Affine3A, Mat3, Vec3};

/// Where an object puts its mesh in the world, for the operations that need to know it.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct ObjectSpace {
    /// Where each axis of the mesh goes, with how it stretches.
    pub axes: Mat3,
    /// Where the origin of the mesh goes.
    pub origin: Vec3,
}

impl Default for ObjectSpace {
    fn default() -> Self {
        Self {
            axes: Mat3::IDENTITY,
            origin: Vec3::ZERO,
        }
    }
}

impl ObjectSpace {
    /// From the place of an object in the world.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    pub fn new(place: &Affine3A) -> Self {
        Self {
            axes: place.matrix3.into(),
            origin: place.translation.into(),
        }
    }

    /// From the space of the mesh to the world.
    pub fn affine(&self) -> Affine3A {
        Affine3A::from_mat3_translation(self.axes, self.origin)
    }
}
