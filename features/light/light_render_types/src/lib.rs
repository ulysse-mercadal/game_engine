//! Lights as the passes see them, on the GPU.

mod shadows;

pub use shadows::{
    CASCADES, MAX_SHADOW_MAPS, SHADOWS_RATIO, SHADOWS_SHADER, ShadowMap, ShadowUniform,
};

use bytemuck::{Pod, Zeroable};
use engine_api::ecs::Resource;
use render_api::wgpu::{Buffer, Sampler, TextureView};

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
    /// To draw before the lights are used. The buffer has the same.
    pub shadows: Vec<ShadowMap>,
    pub masks: MaskTexture,
}

/// What lights go through, one image for each layer of the texture.
pub struct MaskTexture {
    pub view: TextureView,
    pub sampler: Sampler,
    /// Of the mask in each layer, or 0 for a free one.
    pub revisions: Vec<u64>,
}

/// WGSL that reads a [`LightsUniform`] in the group 0, binding 1, and tells what a
/// point receives from a light. It reads the texture of the [`MaskTexture`] in the binding 5,
/// and its sampler in the binding 6. [`SHADOWS_SHADER`] has to come with it.
pub const LIGHTS_SHADER: &str = include_str!("lights.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LightsUniform {
    pub count: u32,
    pub padding: [u32; 3],
    pub lights: [LightUniform; MAX_LIGHTS],
    pub shadows: [ShadowUniform; MAX_SHADOW_MAPS],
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
    /// Of its shadows. A light without shadows has none.
    pub first_map: u32,
    pub map_count: u32,
    /// Layer of its mask, from 1. 0 without a mask.
    pub mask: u32,
    /// Quaternion from the scene to the light, for the mask.
    pub turn: [f32; 4],
}
