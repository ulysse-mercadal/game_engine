use crate::over::{LABEL, Layer, Shader, image_entry};
use crate::values::{GroupValues, OnCard};
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindingResource, Device, Extent3d, Features, Origin3d, Queue, RenderPass,
    TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect, TextureDescriptor,
    TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
};
use scene_render_types::Batch;
use sculpt_types::DrawnValues;

/// How many colors are in a line of the image: the shader reads it that way too.
const WIDTH: usize = DrawnValues::<[u8; 4]>::PAGE;

/// Gives each group of faces its color.
pub struct Groups;

/// The color of each triangle of a mesh, line by line in an image.
pub struct Colors {
    image: Texture,
    group: BindGroup,
    /// How many triangles there are.
    count: usize,
}

impl Layer for Groups {
    const ID: &str = "sculpt.groups";
    type Place = Colors;
    type Values = GroupValues;

    fn shader(device: &Device) -> Option<Shader> {
        let can_count = device.features().contains(Features::PRIMITIVE_INDEX);
        can_count.then(|| Shader {
            start: "enable primitive_index;\n",
            code: include_str!("groups.wgsl"),
            values: None,
            layout: Some(layout(device)),
        })
    }

    fn set(pass: &mut RenderPass, place: &Colors, batch: &Batch) -> bool {
        pass.set_bind_group(1, &place.group, &[]);
        let triangles = batch.mesh.triangles(0);
        place.count == triangles.len() / 3
    }
}

impl OnCard for Colors {
    type Value = [u8; 4];

    fn create(device: &Device, count: usize) -> Option<Self> {
        let size = Extent3d {
            width: WIDTH as u32,
            height: u32::try_from(count.div_ceil(WIDTH)).ok()?,
            depth_or_array_layers: 1,
        };
        let limit = device.limits().max_texture_dimension_2d;
        if count == 0 || size.width.max(size.height) > limit {
            return None;
        }
        let image = device.create_texture(&TextureDescriptor {
            label: LABEL,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = image.create_view(&TextureViewDescriptor::default());
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: LABEL,
            layout: &layout(device),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&view),
            }],
        });
        Some(Self {
            image,
            group,
            count,
        })
    }

    fn count(&self) -> usize {
        self.count
    }

    fn write(&self, queue: &Queue, start: usize, values: &[[u8; 4]]) {
        let to = TexelCopyTextureInfo {
            texture: &self.image,
            mip_level: 0,
            origin: Origin3d {
                x: 0,
                y: (start / WIDTH) as u32,
                z: 0,
            },
            aspect: TextureAspect::All,
        };
        let size = Extent3d {
            width: values.len() as u32,
            height: 1,
            depth_or_array_layers: 1,
        };
        let content = bytemuck::cast_slice(values);
        queue.write_texture(to, content, TexelCopyBufferLayout::default(), size);
    }
}

/// What the shader reads for a mesh.
///
/// # Arguments
///
/// * `device` - The graphics card.
fn layout(device: &Device) -> BindGroupLayout {
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: LABEL,
        entries: &[image_entry(0)],
    })
}
