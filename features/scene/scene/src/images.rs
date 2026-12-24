use crate::mipmaps::Mipmapper;
use render_api::wgpu::{
    AddressMode, Device, Extent3d, FilterMode, MipmapFilterMode, Origin3d, Queue, Sampler,
    SamplerDescriptor, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};
use scene_types::render::GpuImage;
use scene_types::{Filter, Image, Wrap};

/// Sends an image and smaller versions of it, which are used from far away. Without an
/// image, or if it is too large for the card, it is a white pixel.
pub fn upload_image(
    device: &Device,
    queue: &Queue,
    mipmapper: &Mipmapper,
    image: Option<&Image>,
    is_color: bool,
) -> GpuImage {
    let largest = device.limits().max_texture_dimension_2d;
    let image = image.filter(|image| image.size().iter().all(|side| *side <= largest));
    let (size, pixels) = image.map_or(([1, 1], &[255; 4][..]), |it| (it.size(), it.pixels()));
    let format = if is_color {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let texture = create_texture(device, size, format);
    write_pixels(queue, &texture, pixels);
    mipmapper.fill(device, queue, &texture);
    let wrap = image.map_or([Wrap::default(); 2], |image| image.wrap);
    let filter = image.map_or(Filter::default(), |image| image.filter);
    GpuImage {
        view: texture.create_view(&Default::default()),
        sampler: create_sampler(device, wrap, filter),
    }
}

fn create_texture(device: &Device, [width, height]: [u32; 2], format: TextureFormat) -> Texture {
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    device.create_texture(&TextureDescriptor {
        label: Some("scene image"),
        size,
        mip_level_count: size.max_mips(TextureDimension::D2),
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_DST
            | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

fn write_pixels(queue: &Queue, texture: &Texture, pixels: &[u8]) {
    let target = TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: Origin3d::ZERO,
        aspect: TextureAspect::All,
    };
    let layout = TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(texture.width() * 4),
        rows_per_image: None,
    };
    queue.write_texture(target, pixels, layout, texture.size());
}

fn create_sampler(device: &Device, wrap: [Wrap; 2], filter: Filter) -> Sampler {
    let [address_mode_u, address_mode_v] = wrap.map(|wrap| match wrap {
        Wrap::Repeat => AddressMode::Repeat,
        Wrap::Mirror => AddressMode::MirrorRepeat,
        Wrap::Clamp => AddressMode::ClampToEdge,
    });
    // Surfaces seen from the side stay sharp. Cards refuse it for visible pixels.
    let (mag_filter, anisotropy_clamp) = match filter {
        Filter::Smooth => (FilterMode::Linear, 16),
        Filter::Pixelated => (FilterMode::Nearest, 1),
    };
    device.create_sampler(&SamplerDescriptor {
        label: Some("scene image"),
        address_mode_u,
        address_mode_v,
        mag_filter,
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        anisotropy_clamp,
        ..SamplerDescriptor::default()
    })
}
