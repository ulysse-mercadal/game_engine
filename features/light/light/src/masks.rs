//! Puts the masks of the lights in one texture.

use engine_api::Assets;
use light_render_types::MaskTexture;
use light_types::LightMask;
use render_api::wgpu::{
    AddressMode, Device, Extent3d, FilterMode, MipmapFilterMode, Origin3d, Queue,
    SamplerDescriptor, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
    TextureViewDimension,
};
use std::collections::{BTreeMap, BTreeSet};

/// How many masks a frame can have. Each one takes almost 3 MB on the card.
const MAX_MASKS: usize = 64;

/// The masks of a frame. Lights can share the same one.
pub struct Masks<'a> {
    assets: Option<&'a Assets>,
    /// By revision.
    used: BTreeMap<u64, &'a LightMask>,
    /// Revision of the mask in each layer of the texture, or 0 for a free one.
    layers: Vec<u64>,
}

impl<'a> Masks<'a> {
    /// Chooses a layer for each mask.
    ///
    /// # Arguments
    ///
    /// * `assets` - The assets, where the masks are.
    /// * `names` - Names of the masks that lights use, the most useful first. Past [`MAX_MASKS`], lights have none.
    /// * `old` - The layers of the frame before.
    pub fn new<'n>(
        assets: Option<&'a Assets>,
        names: impl Iterator<Item = &'n String>,
        old: &[u64],
    ) -> Self {
        let mut used = BTreeMap::new();
        for (revision, mask) in names.filter_map(|name| find(assets, name)) {
            if used.len() < MAX_MASKS {
                used.insert(revision, mask);
            }
        }
        Self {
            assets,
            layers: choose_layers(old, &used.keys().copied().collect()),
            used,
        }
    }

    /// Layer of a mask, from 1. 0 for a light without a mask, or whose file is not read yet.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the mask, empty for a light without one.
    pub fn place(&self, name: &str) -> u32 {
        let layer = find(self.assets, name).and_then(|(revision, _)| {
            let mut layers = self.layers.iter();
            layers.position(|layer| *layer == revision)
        });
        layer.map_or(0, |layer| layer as u32 + 1)
    }

    /// The texture with the masks of this frame. If the one of the frame before has as
    /// many layers, it is kept, and only the masks that it does not have are sent.
    /// Otherwise a new one is made, and every mask is sent.
    ///
    /// # Arguments
    ///
    /// * `device` - The device.
    /// * `queue` - Where to send what goes to the card.
    /// * `old` - The texture of the frame before.
    pub fn texture(self, device: &Device, queue: &Queue, old: Option<MaskTexture>) -> MaskTexture {
        let same_size = old.filter(|old| old.revisions.len() == self.layers.len());
        let mut texture = same_size.unwrap_or_else(|| create(device, self.layers.len()));
        for (layer, revision) in self.layers.iter().enumerate() {
            if texture.revisions[layer] != *revision
                && let Some(mask) = self.used.get(revision)
            {
                write_mask(queue, texture.view.texture(), mask, layer as u32);
            }
        }
        texture.revisions = self.layers;
        texture
    }
}

/// A mask and its revision. `None` if there is no such mask, or if its file is not read
/// yet.
///
/// # Arguments
///
/// * `assets` - The assets, where the masks are.
/// * `name` - Name of the mask.
fn find<'a>(assets: Option<&'a Assets>, name: &str) -> Option<(u64, &'a LightMask)> {
    let (mask, revision) = assets?.get_with_revision(name)?;
    Some((revision, mask))
}

/// Revision of the mask in each layer, 0 for an empty one. Masks stay where they are,
/// even when no light uses them for a while, until another one needs the place.
///
/// If there are more masks than layers, all of them are placed again, in a number of
/// layers that is a power of 2.
///
/// # Arguments
///
/// * `old` - The layers of the frame before.
/// * `used` - Revisions of the masks that lights use.
fn choose_layers(old: &[u64], used: &BTreeSet<u64>) -> Vec<u64> {
    if used.len() > old.len() {
        let mut layers: Vec<_> = used.iter().copied().collect();
        layers.resize(used.len().next_power_of_two(), 0);
        return layers;
    }
    let mut layers = old.to_vec();
    for revision in used.iter().filter(|it| !old.contains(it)) {
        let free = layers.iter_mut().find(|layer| !used.contains(layer));
        *free.expect("there are enough layers") = *revision;
    }
    layers
}

/// A texture whose layers are all empty.
///
/// # Arguments
///
/// * `device` - The device.
/// * `layers` - Number of layers.
fn create(device: &Device, layers: usize) -> MaskTexture {
    let texture = create_texture(device, layers as u32);
    MaskTexture {
        view: texture.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..TextureViewDescriptor::default()
        }),
        sampler: device.create_sampler(&SamplerDescriptor {
            label: Some("light masks"),
            address_mode_u: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..SamplerDescriptor::default()
        }),
        revisions: vec![0; layers],
    }
}

/// Room for some masks. Without masks, passes still need a texture, so it has one
/// pixel. It has at least two layers, because OpenGL does not see a single one as an
/// array.
///
/// # Arguments
///
/// * `device` - The device.
/// * `count` - Number of masks.
fn create_texture(device: &Device, count: u32) -> Texture {
    let ([width, height], levels) = match count {
        0 => ([1; 2], 1),
        _ => (LightMask::SIZE, LightMask::LEVELS),
    };
    device.create_texture(&TextureDescriptor {
        label: Some("light masks"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: count.max(2),
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8UnormSrgb,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// Sends every level of a mask.
///
/// # Arguments
///
/// * `queue` - Where to send what goes to the card.
/// * `texture` - The texture of the masks.
/// * `mask` - The mask.
/// * `layer` - Layer to replace.
fn write_mask(queue: &Queue, texture: &Texture, mask: &LightMask, layer: u32) {
    for (pixels, mip_level) in mask.levels().zip(0..) {
        let [width, height] = LightMask::level_size(mip_level);
        let target = TexelCopyTextureInfo {
            texture,
            mip_level,
            origin: Origin3d {
                z: layer,
                ..Origin3d::ZERO
            },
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Same as [`choose_layers`], for a list.
    ///
    /// # Arguments
    ///
    /// * `old` - The layers of the frame before.
    /// * `used` - Revisions of the masks that lights use.
    fn layers(old: &[u64], used: &[u64]) -> Vec<u64> {
        choose_layers(old, &used.iter().copied().collect())
    }

    #[test]
    fn a_mask_stays_until_its_layer_is_needed() {
        assert!(layers(&[], &[]).is_empty());
        assert_eq!(layers(&[], &[5]), [5]);
        assert_eq!(layers(&[5], &[]), [5]);
        assert_eq!(layers(&[5], &[7]), [7]);
        assert_eq!(layers(&[5], &[5, 7, 9]), [5, 7, 9, 0]);
        assert_eq!(layers(&[5, 7, 9, 0], &[9]), [5, 7, 9, 0]);
        assert_eq!(layers(&[5, 7, 9, 0], &[7, 11, 12]), [11, 7, 12, 0]);
    }
}
