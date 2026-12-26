use bytemuck::{Pod, Zeroable};
use render_api::wgpu::{
    BindGroup, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType,
    BufferBindingType, Device, Sampler, SamplerBindingType, ShaderStages, Texture,
    TextureSampleType, TextureView, TextureViewDimension,
};
use scene_types::Transparency;
use std::sync::atomic::AtomicU64;

/// Origin of an image among the assets, or 0 for a white one. Edits keep it: they only
/// change a part of the texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageKey {
    pub origin: u64,
    pub role: ImageRole,
}

/// What an image of a material holds, which decides how it is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageRole {
    /// Stored with more precision in the dark, where the eye sees more.
    Color,
    Numbers,
    /// Directions with a length of 1. The shaders find the third side from the two others, which is not always stored.
    Normals,
}

/// Revision of a material, and its images on the card in the order of [`material_layout`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MaterialKey {
    pub revision: u64,
    pub images: Vec<Texture>,
}

pub struct GpuImage {
    pub texture: Texture,
    pub view: TextureView,
    pub sampler: Sampler,
    /// How many edits of the image it has.
    pub edits: AtomicU64,
    /// How much room it takes on the card.
    pub bytes: u64,
}

pub struct GpuMaterial {
    /// Matches [`material_layout`].
    pub group: BindGroup,
    pub double_sided: bool,
    pub transparency: Transparency,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MaterialUniform {
    pub color: [f32; 3],
    pub roughness: f32,
    pub emission: [f32; 3],
    pub metallic: f32,
    pub opacity: f32,
    /// Nothing is drawn where the opacity is lower. Negative if what is behind shows through.
    pub cutoff: f32,
    pub relief: f32,
    pub occlusion: f32,
}

/// How many images a material has.
pub const IMAGE_COUNT: usize = 5;

/// Layout of the materials: a [`MaterialUniform`], then each image followed by its
/// sampler. Passes that draw materials put it at the group 1.
///
/// # Arguments
///
/// * `device` - The device.
pub fn material_layout(device: &Device) -> BindGroupLayout {
    let uniform = BindingType::Buffer {
        ty: BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let image = BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: true },
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    };
    let sampler = BindingType::Sampler(SamplerBindingType::Filtering);
    let images = std::iter::repeat_n([image, sampler], IMAGE_COUNT).flatten();
    let entries = (0..).zip([uniform].into_iter().chain(images));
    let entries = entries.map(|(binding, ty)| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty,
        count: None,
    });
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("material"),
        entries: &entries.collect::<Vec<_>>(),
    })
}

/// WGSL of `surface()`, which every pass that shades materials calls. It reads the
/// material in the group 1.
pub const SURFACE_SHADER: &str = include_str!("surface.wgsl");
