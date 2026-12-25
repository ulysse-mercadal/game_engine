//! Lights of a scene.

mod mask;
mod point;
mod shadows;
mod temperature;

pub use mask::LightMask;
pub use point::PointLight;
pub use shadows::{ShadowQuality, Shadows};
pub use temperature::temperature_color;

/// How many lights an image uses, among the counts of the scene.
pub const ACTIVE_LIGHTS: &str = "light.active";
/// How many it leaves out because there are too many.
pub const LEFT_OUT_LIGHTS: &str = "light.left_out";

use bevy_reflect::Reflect;
use engine_api::ecs::Component;
use glam::Vec3;

/// Light that comes from very far, such as the sun. It goes where the entity looks,
/// from everywhere at once.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "light.directional")]
pub struct DirectionalLight {
    /// Linear.
    pub color: Vec3,
    /// In kelvins. See [`temperature_color`].
    pub temperature: Option<f32>,
    /// In lux.
    pub illuminance: f32,
    pub shadows: Shadows,
    /// From the eye. There is no shadow further than that, and they are more precise when
    /// it is small.
    pub shadow_distance: f32,
    /// Those that it lights, all of them if there is none. Names of `scene.layer`.
    pub layers: Vec<String>,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            temperature: None,
            illuminance: 3.0,
            shadows: Shadows::default(),
            shadow_distance: 100.0,
            layers: Vec::new(),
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
///
/// # Arguments
///
/// * `color` - The color.
/// * `temperature` - In kelvins. Without one, the color stays the same.
fn tinted(color: Vec3, temperature: Option<f32>) -> Vec3 {
    color * temperature.map_or(Vec3::ONE, temperature_color)
}
