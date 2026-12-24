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

/// The masks of a frame. Lights can share the same one.
pub struct Masks<'a> {
    assets: Option<&'a Assets>,
    /// With their revision. They are sorted, so that lights in another order need the same
    /// texture.
    used: Vec<(u64, &'a LightMask)>,
}

impl<'a> Masks<'a> {
    pub fn new<'n>(assets: Option<&'a Assets>, names: impl Iterator<Item = &'n String>) -> Self {
        let mut masks = Self {
            assets,
            used: Vec::new(),
        };
        masks.used = names.filter_map(|name| masks.find(name)).collect();
        masks.used.sort_by_key(|(revision, _)| *revision);
        masks.used.dedup_by_key(|(revision, _)| *revision);
        masks
    }

    fn find(&self, name: &str) -> Option<(u64, &'a LightMask)> {
        let (mask, revision) = self.assets?.get_with_revision(name)?;
        Some((revision, mask))
    }

    /// Place of a mask in the texture, from 1. 0 for a light without a mask, or whose file is
    /// not read yet.
    pub fn place(&self, name: &str) -> u32 {
        let Some((revision, _)) = self.find(name) else {
            return 0;
        };
        let place = self.used.binary_search_by_key(&revision, |(it, _)| *it);
        place.map_or(0, |index| index as u32 + 1)
    }

    /// Keeps the texture of the frame before if it has the same masks.
    pub fn texture(&self, device: &Device, queue: &Queue, old: Option<MaskTexture>) -> MaskTexture {
        let revisions: Vec<_> = self.used.iter().map(|(revision, _)| *revision).collect();
        if let Some(old) = old.filter(|old| old.revisions == revisions) {
            return old;
        }
        let texture = create_texture(device, revisions.len() as u32);
        for ((_, mask), layer) in self.used.iter().zip(0..) {
            write_mask(queue, &texture, mask, layer);
        }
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
            revisions,
        }
    }
}

fn create_texture(device: &Device, count: u32) -> Texture {
    // Without masks, passes still need a texture.
    let ([width, height], levels) = match count {
        0 => ([1; 2], 1),
        _ => (LightMask::SIZE, LightMask::LEVELS),
    };
    device.create_texture(&TextureDescriptor {
        label: Some("light masks"),
        size: Extent3d {
            width,
            height,
            // OpenGL does not see a single one as an array.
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
