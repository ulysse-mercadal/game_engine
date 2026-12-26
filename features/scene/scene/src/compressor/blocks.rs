use super::shrink::{Tones, shrink};
use block_compression::encode::compress_rgba8;
use block_compression::{BC7Settings, CompressionVariant};
use render_api::wgpu::TextureFormat;
use scene_render_types::ImageRole;
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

/// Of a block, in pixels.
pub const SIDE: u32 = 4;
/// How many rows of blocks are compressed before looking whether to stop.
const ROWS: u32 = 16;

/// An image that is compressed, with its smaller versions.
pub struct Blocks {
    pub format: TextureFormat,
    /// Width and height of the largest one, in pixels.
    pub size: [u32; 2],
    /// The blocks of each version, the largest one first.
    pub data: Vec<u8>,
}

impl Blocks {
    /// Compresses an image and its smaller versions. `None` if it was stopped.
    ///
    /// # Arguments
    ///
    /// * `size` - Width and height.
    /// * `pixels` - Red, green, blue and alpha, row by row from the top.
    /// * `role` - What it is for.
    /// * `stop` - Tells to stop.
    pub fn new(size: [u32; 2], pixels: &[u8], role: ImageRole, stop: &AtomicBool) -> Option<Self> {
        let is_opaque = pixels.chunks_exact(4).all(|pixel| pixel[3] == u8::MAX);
        let (format, method) = match role {
            ImageRole::Color => (TextureFormat::Bc7RgbaUnormSrgb, bc7(is_opaque, role)),
            ImageRole::Numbers => (TextureFormat::Bc7RgbaUnorm, bc7(is_opaque, role)),
            ImageRole::Normals => (TextureFormat::Bc5RgUnorm, CompressionVariant::BC5),
        };
        let tones = Tones::new(role == ImageRole::Color);
        let mut data = Vec::new();
        let (mut now, mut level) = (size, Cow::Borrowed(pixels));
        loop {
            compress(method, now, &level, &mut data, stop)?;
            if now == [1, 1] {
                return Some(Self { format, size, data });
            }
            let next = now.map(|side| (side / 2).max(1));
            level = Cow::Owned(shrink(&level, now, next, &tones));
            now = next;
        }
    }
}

/// How to compress into the format BC7. The channels of an image of numbers have nothing to do with each other, which
/// takes longer to keep.
///
/// # Arguments
///
/// * `is_opaque` - Whether it hides everything.
/// * `role` - What the image is for.
fn bc7(is_opaque: bool, role: ImageRole) -> CompressionVariant {
    CompressionVariant::BC7(match (is_opaque, role) {
        (true, ImageRole::Color) => BC7Settings::opaque_ultra_fast(),
        (true, _) => BC7Settings::opaque_very_fast(),
        (false, ImageRole::Color) => BC7Settings::alpha_ultrafast(),
        (false, _) => BC7Settings::alpha_very_fast(),
    })
}

/// Adds the blocks of an image after the others. `None` if it was stopped.
///
/// # Arguments
///
/// * `method` - How to compress it.
/// * `size` - Width and height.
/// * `pixels` - Its pixels.
/// * `data` - Where to add them.
/// * `stop` - Tells to stop.
fn compress(
    method: CompressionVariant,
    size: [u32; 2],
    pixels: &[u8],
    data: &mut Vec<u8>,
    stop: &AtomicBool,
) -> Option<()> {
    let whole = size.map(|side| side.next_multiple_of(SIDE));
    let pixels = fill_blocks(pixels, size, whole);
    let stride = whole[0] * 4;
    for part in pixels.chunks((stride * SIDE * ROWS) as usize) {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let height = part.len() as u32 / stride;
        let start = data.len();
        data.resize(start + method.blocks_byte_size(whole[0], height), 0);
        compress_rgba8(method, part, &mut data[start..], whole[0], height, stride);
    }
    Some(())
}

/// Makes an image larger, for it to be made of whole blocks. The last pixels of each side go on.
///
/// # Arguments
///
/// * `pixels` - Its pixels.
/// * `size` - Width and height.
/// * `whole` - The new ones.
fn fill_blocks(pixels: &[u8], size: [u32; 2], whole: [u32; 2]) -> Cow<'_, [u8]> {
    if size == whole {
        return Cow::Borrowed(pixels);
    }
    let all = (0..whole[1]).flat_map(|y| (0..whole[0]).map(move |x| [x, y]));
    let all = all.flat_map(|[x, y]| {
        let (x, y) = (x.min(size[0] - 1), y.min(size[1] - 1));
        let start = (y * size[0] + x) as usize * 4;
        pixels[start..start + 4].iter().copied()
    });
    Cow::Owned(all.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use block_compression::decode::decompress_blocks_as_rgba8;

    /// Blocks once they are pixels again, for each version of the image.
    ///
    /// # Arguments
    ///
    /// * `blocks` - The blocks.
    fn read(blocks: &Blocks) -> Vec<Vec<u8>> {
        let format = match blocks.format {
            TextureFormat::Bc5RgUnorm => CompressionVariant::BC5,
            _ => bc7(true, ImageRole::Color),
        };
        let (mut size, mut data) = (blocks.size, &blocks.data[..]);
        let mut levels = Vec::new();
        while !data.is_empty() {
            let [width, height] = size.map(|side| side.next_multiple_of(SIDE));
            let (level, rest) = data.split_at(format.blocks_byte_size(width, height));
            let mut pixels = vec![0; (width * height * 4) as usize];
            decompress_blocks_as_rgba8(format, width, height, level, &mut pixels);
            levels.push(pixels);
            (size, data) = (size.map(|side| (side / 2).max(1)), rest);
        }
        levels
    }

    #[test]
    fn it_looks_like_the_image() {
        let size = [64, 32];
        let all = (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| [x, y]));
        for alpha in [u8::MAX, 100] {
            let pixels = all.clone();
            let pixels = pixels.flat_map(|[x, y]| {
                [x * 4, y * 8, 255 - x * 2]
                    .map(|it| it as u8)
                    .into_iter()
                    .chain([alpha])
            });
            let pixels: Vec<_> = pixels.collect();
            let blocks =
                Blocks::new(size, &pixels, ImageRole::Color, &AtomicBool::new(false)).unwrap();
            let levels = read(&blocks);
            assert_eq!(levels.len(), 7);
            assert_eq!(levels[6].len(), 4 * 16);
            let mut differences = levels[0].iter().zip(&pixels).map(|(a, b)| a.abs_diff(*b));
            assert!(differences.all(|it| it <= 6), "{alpha}");
            assert!(blocks.data.len() * 2 < pixels.len());
        }
    }

    #[test]
    fn normals_only_keep_two_channels() {
        let size = [16, 16];
        let pixels = (0..=255).flat_map(|it| [it, 255 - it, 9, 255]);
        let pixels: Vec<u8> = pixels.collect();
        let never = AtomicBool::new(false);
        let blocks = Blocks::new(size, &pixels, ImageRole::Normals, &never).unwrap();
        let levels = read(&blocks);
        for (read, pixel) in levels[0].chunks(4).zip(pixels.chunks(4)) {
            let is_close = |channel: usize| read[channel].abs_diff(pixel[channel]) <= 6;
            assert!(is_close(0) && is_close(1), "{read:?} {pixel:?}");
        }
    }

    #[test]
    fn it_can_be_stopped() {
        let pixels = [0; 64 * 64 * 4];
        assert!(Blocks::new([64; 2], &pixels, ImageRole::Color, &AtomicBool::new(true)).is_none());
    }
}
