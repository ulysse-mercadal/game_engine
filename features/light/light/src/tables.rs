//! Sends lists of numbers to the shaders, as textures: every card can read those, however long they are.

use bytemuck::{Pod, cast_slice};
use light_render_types::TABLE_WIDTH;
use render_api::wgpu::{
    Device, Extent3d, Queue, TexelCopyBufferLayout, TextureDescriptor, TextureDimension,
    TextureFormat, TextureUsages, TextureView,
};

/// Puts values in the pixels of a texture, row by row. The texture of the frame before is used again if it is large
/// enough. What is after the values does not count.
///
/// # Arguments
///
/// * `device` - The device.
/// * `queue` - Where to send what goes to the card.
/// * `old` - The texture of the frame before.
/// * `format` - Of the pixels. A value takes one or several of them.
/// * `values` - The values.
pub fn send<T: Pod>(
    device: &Device,
    queue: &Queue,
    old: Option<&TextureView>,
    format: TextureFormat,
    values: &[T],
) -> TextureView {
    let pixel = format.block_copy_size(None).unwrap_or(1);
    let row = (TABLE_WIDTH * pixel) as usize;
    let mut bytes = cast_slice::<_, u8>(values).to_vec();
    let rows = bytes.len().div_ceil(row) as u32;
    bytes.resize(rows as usize * row, 0);
    let fitting = old.filter(|old| old.texture().height() >= rows);
    let view = fitting.cloned();
    let view = view.unwrap_or_else(|| create(device, format, rows.max(1).next_power_of_two()));
    let layout = TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(row as u32),
        rows_per_image: None,
    };
    let size = Extent3d {
        width: TABLE_WIDTH,
        height: rows,
        depth_or_array_layers: 1,
    };
    if rows > 0 {
        queue.write_texture(view.texture().as_image_copy(), &bytes, layout, size);
    }
    view
}

/// An empty texture.
///
/// # Arguments
///
/// * `device` - The device.
/// * `format` - Of the pixels.
/// * `rows` - How many rows of [`TABLE_WIDTH`] pixels it has.
fn create(device: &Device, format: TextureFormat, rows: u32) -> TextureView {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("lights"),
        size: Extent3d {
            width: TABLE_WIDTH,
            height: rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}
