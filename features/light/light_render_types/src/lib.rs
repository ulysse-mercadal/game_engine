//! Lights as the passes see them, on the GPU.

mod shadows;

pub use shadows::{
    CASCADES, MAX_SHADOW_MAPS, SHADOWS_RATIO, SHADOWS_SHADER, ShadowMap, ShadowUniform,
};

use bytemuck::{Pod, Zeroable};
use engine_api::ecs::Resource;
use render_api::wgpu::{Buffer, Sampler, TextureView};

/// How many lights passes can draw at the same time.
pub const MAX_LIGHTS: usize = 1024;

/// Columns, rows and slices of the cells in front of the eye. Each one knows which lights reach it. `lights.wgsl`
/// has the same.
pub const GRID: [u32; 3] = [16, 9, 24];

/// How many pixels there are in a row of the textures of [`SceneLights`]. `lights.wgsl` has the same.
pub const TABLE_WIDTH: u32 = 2048;

/// The lights on the GPU.
#[derive(Resource)]
#[resource(id = "light.lights")]
pub struct SceneLights {
    /// Holds a [`LightsUniform`].
    pub buffer: Buffer,
    /// Holds each [`LightUniform`], those to look at everywhere first. `Rgba32Uint`.
    pub lights: TextureView,
    /// Holds two numbers for each cell of the [`GRID`]: where its lights start and end in the numbers that follow
    /// those of all the cells. `R32Uint`.
    pub cells: TextureView,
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

/// WGSL that reads a [`LightsUniform`] in the group 0, binding 1, tells which lights reach a point, and what it
/// receives from each of them. It reads the texture of the [`MaskTexture`] in the binding 5, its sampler in the
/// binding 6, then the lights and the cells of [`SceneLights`] in 7 and 8. [`SHADOWS_SHADER`] has to come with it,
/// and the view in the binding 0.
pub const LIGHTS_SHADER: &str = include_str!("lights.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LightsUniform {
    pub grid: GridUniform,
    pub shadows: [ShadowUniform; MAX_SHADOW_MAPS],
}

/// How to find the cell of a point.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct GridUniform {
    /// The distance where the first slice starts, or its logarithm in perspective.
    pub start: f32,
    /// How many slices there are for each unit of the same.
    pub scale: f32,
    /// How many lights to look at everywhere.
    pub suns: u32,
    pub padding: u32,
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
