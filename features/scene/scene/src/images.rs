use crate::compressor::Blocks;
use crate::mipmaps::Mipmapper;
use render_api::wgpu::util::{DeviceExt, TextureDataOrder};
use render_api::wgpu::{
    AddressMode, Device, Extent3d, FilterMode, MipmapFilterMode, Origin3d, Queue, Sampler,
    SamplerDescriptor, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
};
use scene_render_types::GpuImage;
use scene_types::{Area, Filter, Image, Wrap};
use std::sync::atomic::{AtomicU64, Ordering};

/// Sends an image and smaller versions of it, which are used from far away. Without an
/// image, it is a white pixel.
///
/// # Arguments
///
/// * `device` - The device.
/// * `queue` - Where to send what goes to the card.
/// * `mipmapper` - Draws the smaller versions.
/// * `image` - The image.
/// * `is_color` - Whether the image holds colors, which are stored with more precision in the dark, and not plain numbers.
pub fn upload_image(
    device: &Device,
    queue: &Queue,
    mipmapper: &Mipmapper,
    image: Option<&Image>,
    is_color: bool,
) -> GpuImage {
    let (size, pixels) = image.map_or(([1, 1], &[255; 4][..]), |it| (it.size(), it.pixels()));
    let format = if is_color {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let usage = TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    let texture = device.create_texture(&describe(size, format, usage));
    let whole = Area { min: [0, 0], size };
    write_area(queue, &texture, whole, pixels);
    mipmapper.fill(device, queue, &texture);
    let wrap = image.map_or([Wrap::default(); 2], |image| image.wrap);
    let filter = image.map_or(Filter::default(), |image| image.filter);
    let sampler = create_sampler(device, wrap, filter);
    on_card(texture, sampler, image.map_or(0, Image::edits))
}

/// Sends an image that is compressed.
///
/// # Arguments
///
/// * `device` - The device. It can read such images.
/// * `queue` - Where to send what goes to the card.
/// * `sent` - The same image, as it was sent before.
/// * `blocks` - What to send.
pub fn upload_blocks(device: &Device, queue: &Queue, sent: &GpuImage, blocks: &Blocks) -> GpuImage {
    let format = match sent.texture.format().is_srgb() {
        true => TextureFormat::Bc7RgbaUnormSrgb,
        false => TextureFormat::Bc7RgbaUnorm,
    };
    let look = describe(blocks.size, format, TextureUsages::empty());
    let order = TextureDataOrder::MipMajor;
    let texture = device.create_texture_with_data(queue, &look, order, &blocks.data);
    let edits = sent.edits.load(Ordering::Relaxed);
    on_card(texture, sent.sampler.clone(), edits)
}

/// What is known of an image that was sent.
///
/// # Arguments
///
/// * `texture` - Where it is.
/// * `sampler` - How to read it.
/// * `edits` - How many edits of the image it has.
fn on_card(texture: Texture, sampler: Sampler, edits: u64) -> GpuImage {
    let format = texture.format();
    let block = format.block_dimensions();
    let block_size = format.block_copy_size(None).unwrap_or(0);
    let levels = (0..texture.mip_level_count()).map(|level| {
        let [width, height] =
            [texture.width(), texture.height()].map(|side| (side >> level).max(1));
        u64::from(width.div_ceil(block.0)) * u64::from(height.div_ceil(block.1))
    });
    GpuImage {
        view: texture.create_view(&Default::default()),
        bytes: levels.sum::<u64>() * u64::from(block_size),
        texture,
        sampler,
        edits: AtomicU64::new(edits),
    }
}

/// What must be sent again for a texture to be like its image. Nothing if it already
/// is, and the whole image if the changes are not known anymore or cover as many
/// pixels.
///
/// # Arguments
///
/// * `sent` - The texture.
/// * `image` - The image.
/// * `is_whole` - Whether it cannot change without being sent whole.
pub fn missing_areas(sent: &GpuImage, image: &Image, is_whole: bool) -> Vec<Area> {
    let whole = Area {
        min: [0, 0],
        size: image.size(),
    };
    let changes = image.changes_since(sent.edits.load(Ordering::Relaxed));
    let changes: Option<Vec<_>> = changes.map(Iterator::collect);
    let is_small = |areas: &Vec<Area>| {
        let count: usize = areas.iter().map(|area| area.pixel_count()).sum();
        count == 0 || count < whole.pixel_count() && !is_whole
    };
    changes.filter(is_small).unwrap_or_else(|| vec![whole])
}

/// Sends parts of an image again, and draws the smaller versions of it.
///
/// # Arguments
///
/// * `device` - The device.
/// * `queue` - Where to send what goes to the card.
/// * `mipmapper` - Draws the smaller versions.
/// * `sent` - The texture.
/// * `image` - The image.
/// * `areas` - The parts to send, from [`missing_areas`].
///
/// # Panics
///
/// Panics if an area is not in the image, which does not happen with those of
/// [`missing_areas`].
pub fn update_image(
    device: &Device,
    queue: &Queue,
    mipmapper: &Mipmapper,
    sent: &GpuImage,
    image: &Image,
    areas: &[Area],
) {
    for area in areas {
        write_area(queue, &sent.texture, *area, &image.copy(*area));
    }
    mipmapper.fill(device, queue, &sent.texture);
    sent.edits.store(image.edits(), Ordering::Relaxed);
}

/// A texture that shaders read, with room for the smaller versions.
///
/// # Arguments
///
/// * `width` - Its width.
/// * `height` - Its height.
/// * `format` - What a pixel is.
/// * `usage` - What else it is for.
fn describe(
    [width, height]: [u32; 2],
    format: TextureFormat,
    usage: TextureUsages,
) -> TextureDescriptor<'static> {
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    TextureDescriptor {
        label: Some("scene image"),
        size,
        mip_level_count: size.max_mips(TextureDimension::D2),
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::TEXTURE_BINDING | usage,
        view_formats: &[],
    }
}

/// Sends a part of an image, without the smaller versions.
///
/// # Arguments
///
/// * `queue` - Where to send what goes to the card.
/// * `texture` - Where it goes.
/// * `area` - The part.
/// * `pixels` - Its pixels, row by row.
fn write_area(queue: &Queue, texture: &Texture, area: Area, pixels: &[u8]) {
    let [x, y] = area.min;
    let [width, height] = area.size;
    let target = TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: Origin3d { x, y, z: 0 },
        aspect: TextureAspect::All,
    };
    let layout = TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(width * 4),
        rows_per_image: None,
    };
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    queue.write_texture(target, pixels, layout, size);
}

/// Tells how to read an image. A smooth one stays sharp when a surface is seen from the
/// side. Cards refuse this for an image whose pixels must be visible.
///
/// # Arguments
///
/// * `device` - The device.
/// * `wrap` - What is beyond the sides, for each direction.
/// * `filter` - What is between the pixels.
fn create_sampler(device: &Device, wrap: [Wrap; 2], filter: Filter) -> Sampler {
    let [address_mode_u, address_mode_v] = wrap.map(|wrap| match wrap {
        Wrap::Repeat => AddressMode::Repeat,
        Wrap::Mirror => AddressMode::MirrorRepeat,
        Wrap::Clamp => AddressMode::ClampToEdge,
    });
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
