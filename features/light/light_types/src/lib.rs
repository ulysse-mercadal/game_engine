//! Lights, as the scene and the passes see them.

use bevy_reflect::Reflect;
use bytemuck::{Pod, Zeroable};
use engine_api::ecs::{Component, Resource};
use glam::Vec3;
use render_api::wgpu::Buffer;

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

/// How many lights passes can draw at the same time. `lights.wgsl` has the same.
pub const MAX_LIGHTS: usize = 64;

/// The lights on the GPU.
#[derive(Resource)]
#[resource(id = "light.lights")]
pub struct SceneLights {
    /// Holds a [`LightsUniform`].
    pub buffer: Buffer,
    /// Lights of the scene that did not fit.
    pub left_out: usize,
}

/// WGSL that reads a [`LightsUniform`] in the group 0, binding 1, and tells what a
/// point receives from a light.
pub const LIGHTS_SHADER: &str = include_str!("lights.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LightsUniform {
    pub count: u32,
    pub padding: [u32; 3],
    pub lights: [LightUniform; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LightUniform {
    /// Position of a point, or direction in which the light goes.
    pub place: [f32; 3],
    /// 0 for a directional light.
    pub range: f32,
    /// Multiplied by the intensity.
    pub color: [f32; 3],
    pub padding: f32,
}
