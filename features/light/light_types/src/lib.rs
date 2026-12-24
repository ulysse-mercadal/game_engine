//! Lights of a scene.

use bevy_reflect::Reflect;
use engine_api::ecs::Component;
use glam::Vec3;

/// Light that comes from a point, in every direction.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq)]
#[component(id = "light.point")]
pub struct PointLight {
    /// Linear.
    pub color: Vec3,
    /// In candela.
    pub intensity: f32,
    /// The light fades out and stops at this distance.
    pub range: f32,
}

impl Default for PointLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            intensity: 10.0,
            range: 20.0,
        }
    }
}

/// Light that comes from very far, such as the sun. It goes where the entity looks,
/// from everywhere at once.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq)]
#[component(id = "light.directional")]
pub struct DirectionalLight {
    /// Linear.
    pub color: Vec3,
    /// In lux.
    pub illuminance: f32,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            illuminance: 3.0,
        }
    }
}
