//! Shows images of the engine as a window does.

use render::{Gpu, Presenter};
use render_api::wgpu::{
    Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
};

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// A square texture.
///
/// # Arguments
///
/// * `gpu` - Where to create it.
/// * `side` - In pixels.
fn texture(gpu: &Gpu, side: u32) -> Texture {
    gpu.device.create_texture(&TextureDescriptor {
        label: Some("test"),
        size: extent(side),
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage: TextureUsages::COPY_SRC
            | TextureUsages::COPY_DST
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

/// The size of a square texture.
///
/// # Arguments
///
/// * `side` - In pixels.
fn extent(side: u32) -> Extent3d {
    Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: 1,
    }
}

/// A window that was just resized shows the last image until there is another one.
#[test]
fn an_image_of_another_size_covers_the_target() {
    const COLORS: [[u8; 4]; 4] = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
    ];
    for gpu in render_testing::all() {
        let image = texture(gpu, 2);
        let place = TexelCopyTextureInfo {
            texture: &image,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        };
        let layout = TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(8),
            rows_per_image: None,
        };
        let pixels = COLORS.concat();
        gpu.queue.write_texture(place, &pixels, layout, extent(2));
        let presenter = Presenter::new(&gpu.device, FORMAT);
        for side in [2, 6, 1] {
            let target = texture(gpu, side);
            let [from, to] =
                [&image, &target].map(|it| it.create_view(&TextureViewDescriptor::default()));
            presenter.copy(&gpu.device, &gpu.queue, &from, &to);
            let pixels = gpu.read(&target).expect("the pixels are read");
            for (index, pixel) in pixels.chunks_exact(4).enumerate() {
                let [x, y] = [index as u32 % side, index as u32 / side];
                let [x, y] = [x, y].map(|it| (it * 2 + 1) / side);
                assert_eq!(pixel, COLORS[(y * 2 + x) as usize], "{x} {y} of {side}");
            }
        }
    }
}
