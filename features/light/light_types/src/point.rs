use crate::{Shadows, tinted};
use bevy_reflect::Reflect;
use engine_api::ecs::{Component, MigrationError, Value};
use glam::Vec3;
use std::f32::consts::PI;

/// Light that comes from a small ball, in every direction.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "light.point", version = 2, migrate = migrate)]
pub struct PointLight {
    /// Linear.
    pub color: Vec3,
    /// In kelvins. See [`temperature_color`](crate::temperature_color).
    pub temperature: Option<f32>,
    /// In lumens, for the whole light. See [`candela`](Self::candela).
    pub intensity: f32,
    /// The light fades out and stops at this distance.
    pub range: f32,
    /// Of the ball. A larger one has larger reflections. What is inside has no shadow.
    pub radius: f32,
    pub shadows: Shadows,
    /// Image that the light goes through, from the folder of the assets. Empty for none. See
    /// [`LightMask`](crate::LightMask).
    pub mask: String,
    /// Those that it lights, all of them if there is none. Names of `scene.layer`.
    pub layers: Vec<String>,
}

impl Default for PointLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            temperature: None,
            intensity: 120.0,
            range: 20.0,
            radius: 0.0,
            shadows: Shadows::default(),
            mask: String::new(),
            layers: Vec::new(),
        }
    }
}

/// A light goes in every direction.
const SPHERE: f32 = 4.0 * PI;

impl PointLight {
    /// The intensity of a light that gives so much in each direction.
    ///
    /// # Arguments
    ///
    /// * `candela` - What it gives in each direction.
    pub fn lumens(candela: f32) -> f32 {
        candela * SPHERE
    }

    /// What a surface that faces the light receives at 1 meter, in lux.
    pub fn candela(&self) -> f32 {
        self.intensity / SPHERE
    }

    /// The same for each color.
    pub fn received(&self) -> Vec3 {
        tinted(self.color, self.temperature) * self.candela()
    }
}

/// The intensity was in candela.
///
/// # Arguments
///
/// * `value` - The light, as it was saved.
fn migrate(_: u32, mut value: Value) -> Result<Value, MigrationError> {
    if let Some(intensity) = value.get_mut("intensity")
        && let Some(candela) = intensity.as_f64()
    {
        *intensity = f64::from(PointLight::lumens(candela as f32)).into();
    }
    Ok(value)
}
