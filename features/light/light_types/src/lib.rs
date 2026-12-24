//! Lights of a scene.

mod point;
mod temperature;

pub use point::PointLight;
pub use temperature::temperature_color;

use bevy_reflect::Reflect;
use engine_api::ecs::Component;
use glam::Vec3;

/// Light that comes from very far, such as the sun. It goes where the entity looks,
/// from everywhere at once.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq)]
#[component(id = "light.directional")]
pub struct DirectionalLight {
    /// Linear.
    pub color: Vec3,
    /// In kelvins. See [`temperature_color`].
    pub temperature: Option<f32>,
    /// In lux.
    pub illuminance: f32,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            temperature: None,
            illuminance: 3.0,
        }
    }
}

impl DirectionalLight {
    /// What a surface that faces the light receives.
    pub fn received(&self) -> Vec3 {
        tinted(self.color, self.temperature) * self.illuminance
    }
}

/// A color through which goes a light of this temperature.
fn tinted(color: Vec3, temperature: Option<f32>) -> Vec3 {
    color * temperature.map_or(Vec3::ONE, temperature_color)
}
