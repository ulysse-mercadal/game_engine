//! Lights as the passes see them, on the GPU.

use bytemuck::{Pod, Zeroable};
use engine_api::ecs::Resource;
use render_api::wgpu::Buffer;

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
    /// What a surface that faces the light receives, at 1 meter from a point.
    pub color: [f32; 3],
    /// Of the ball that shines. 0 for a point or a directional light.
    pub radius: f32,
    /// Bits of the layers that it lights.
    pub layers: u32,
    pub padding: [u32; 3],
}
