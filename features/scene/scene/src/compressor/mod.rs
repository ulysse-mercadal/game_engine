mod blocks;
mod shrink;

pub use blocks::Blocks;

use crate::background::Background;
use engine_api::ecs::Resource;
use render_api::wgpu::{Device, Features};
use render_api::{ExtractContext, Sending};
use scene_render_types::{Compression, ImageKey};
use scene_types::{Filter, Image};
use std::sync::atomic::AtomicBool;

/// How many pixels can be worked on at the same time, unless a single image has more.
const AT_ONCE: usize = 1 << 20;
/// An image with fewer pixels does not take enough room for it to matter.
const FEWEST_PIXELS: usize = 128 * 128;

/// Compresses images in the background, so that they take four times less room on the card, which also reads them faster.
///
/// Those that must stay exact are left out: the ones whose pixels are visible, and the ones that changed in place once,
/// since they are likely to change again.
#[derive(Resource)]
#[resource(id = "scene.compressor")]
pub struct Compressor {
    images: Background<ImageKey, Blocks>,
    is_on: bool,
}

impl Default for Compressor {
    fn default() -> Self {
        Self {
            images: Background::new(AT_ONCE),
            is_on: false,
        }
    }
}

impl Compressor {
    /// Takes what runs in the background, and whether to use it.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world, the settings and the card.
    pub fn follow(&mut self, ctx: &ExtractContext) {
        self.images.follow(ctx.world);
        let wanted = ctx.settings.get::<Compression>().copied();
        self.is_on = wanted.unwrap_or_default().is_on && can_read(ctx.device);
    }

    /// An image once it is compressed, given once. `None` if it is not done yet, or if it has to wait.
    ///
    /// # Arguments
    ///
    /// * `key` - What makes it different from the others.
    /// * `image` - The image.
    /// * `sending` - How much can be sent in this frame.
    pub fn blocks(
        &mut self,
        key: ImageKey,
        image: &Image,
        sending: &mut Sending,
    ) -> Option<Blocks> {
        if !self.is_on || image.edits() > 0 {
            self.images.forget(key);
            return None;
        }
        if !is_useful(image) {
            return None;
        }
        let (count, bytes) = (image.pixels().len() / 4, |blocks: &Blocks| {
            blocks.data.len()
        });
        self.images.take(key, count, sending, bytes, || {
            let (size, pixels) = (image.size(), image.share_pixels());
            move |stop: &AtomicBool| Blocks::new(size, &pixels, key.role, stop)
        })
    }

    /// Ends a frame. What is about the images that it did not use stops.
    ///
    /// # Arguments
    ///
    /// * `is_used` - Tells whether the frame drew this image.
    pub fn end_frame(&mut self, is_used: impl Fn(&ImageKey) -> bool) {
        self.images.end_frame(is_used);
    }
}

/// Whether a card can read compressed images.
///
/// # Arguments
///
/// * `device` - The card.
fn can_read(device: &Device) -> bool {
    device.features().contains(Features::TEXTURE_COMPRESSION_BC)
}

/// Whether to compress an image. Cards only take those that are made of whole blocks.
///
/// # Arguments
///
/// * `image` - The image.
fn is_useful(image: &Image) -> bool {
    let is_whole = image
        .size()
        .iter()
        .all(|side| side.is_multiple_of(blocks::SIDE));
    is_whole && image.filter == Filter::Smooth && image.pixels().len() / 4 >= FEWEST_PIXELS
}
