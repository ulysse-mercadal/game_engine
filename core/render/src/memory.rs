//! Textures and buffers behind the resources of a plan.

use crate::graph::{Access, Plan, ResourceDesc, Slot, StepId, TextureSlot};
use render_api::PortResource;
use render_api::wgpu::{
    Buffer, BufferDescriptor, BufferUsages, Device, Extent3d, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureView, TextureViewDescriptor,
};
use std::collections::HashMap;

/// Every use a pass can make of a buffer.
const BUFFER_USAGES: BufferUsages = BufferUsages::STORAGE
    .union(BufferUsages::INDIRECT)
    .union(BufferUsages::VERTEX)
    .union(BufferUsages::INDEX)
    .union(BufferUsages::COPY_SRC)
    .union(BufferUsages::COPY_DST);

/// A texture that can be shown on screen.
#[derive(Clone, Debug)]
pub struct Image {
    pub texture: Texture,
    pub view: TextureView,
}

#[derive(Clone)]
enum Stored {
    Texture(Box<StoredTexture>),
    Buffer(Buffer),
}

#[derive(Clone)]
struct StoredTexture {
    image: Image,
    /// For inputs. Only sees the depth of a texture that also has a stencil.
    read: TextureView,
}

impl Stored {
    /// In bytes. The card may use a bit more.
    fn size(&self) -> u64 {
        match self {
            Self::Texture(stored) => {
                let texture = &stored.image.texture;
                texture
                    .format()
                    .theoretical_memory_footprint(texture.size())
            }
            Self::Buffer(buffer) => buffer.size(),
        }
    }
}

/// The pass that creates a resource, and the name of its output.
type Creator = (StepId, String);

#[derive(Default)]
pub struct Memory {
    textures: Vec<(TextureSlot, Stored)>,
    buffers: Vec<(u64, Stored)>,
    histories: HashMap<Creator, History>,
}

#[derive(Clone)]
struct History {
    desc: ResourceDesc,
    /// One is written while the other holds the previous frame.
    copies: [Stored; 2],
    /// First frame that writes it.
    since: u64,
}

impl Memory {
    /// Allocates what a plan needs. What fits is taken from `old`, which keeps the
    /// histories when something else in the pipeline changes. `frame` is the next one.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    /// * `plan` - The plan.
    /// * `old` - The memory of the previous plan.
    /// * `frame` - Number of the next frame.
    pub fn new(device: &Device, plan: &Plan, old: &Self, frame: u64) -> Self {
        let texture = |slot: &TextureSlot| create_texture(device, "shared", slot);
        let buffer = |size: &u64| create_buffer(device, "shared", *size);
        let histories = plan.resources.iter();
        let histories = histories.filter(|resource| resource.slot == Slot::History);
        Self {
            textures: reuse(&plan.textures, &old.textures, texture),
            buffers: reuse(&plan.buffers, &old.buffers, buffer),
            histories: histories
                .map(|resource| {
                    let old = old.histories.get(&resource.created_by);
                    let old = old.filter(|old| old.desc == resource.desc).cloned();
                    let history = old.unwrap_or_else(|| History {
                        desc: resource.desc,
                        copies: [(); 2].map(|()| create_history(device, resource)),
                        since: frame,
                    });
                    (resource.created_by.clone(), history)
                })
                .collect(),
        }
    }

    /// In bytes.
    pub fn size(&self) -> u64 {
        let shared = self.textures.iter().map(|(_, stored)| stored);
        let shared = shared.chain(self.buffers.iter().map(|(_, stored)| stored));
        let histories = self.histories.values().flat_map(|history| &history.copies);
        shared.chain(histories).map(Stored::size).sum()
    }

    /// The image behind a resource, if it is a texture.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan of the frame.
    /// * `access` - What a pass reads or writes.
    /// * `frame` - Number of the frame.
    pub fn image(&self, plan: &Plan, access: Access, frame: u64) -> Option<&Image> {
        match self.stored(plan, access, frame) {
            Stored::Texture(texture) => Some(&texture.image),
            Stored::Buffer(_) => None,
        }
    }

    /// What a pass gets for one of its inputs.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan of the frame.
    /// * `access` - What a pass reads or writes.
    /// * `frame` - Number of the frame.
    pub fn input(&self, plan: &Plan, access: Access, frame: u64) -> PortResource<'_> {
        match self.stored(plan, access, frame) {
            Stored::Texture(texture) => texture_port(&texture.image, &texture.read),
            Stored::Buffer(buffer) => PortResource::Buffer(buffer),
        }
    }

    /// What a pass gets for one of its outputs.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan of the frame.
    /// * `access` - What a pass reads or writes.
    /// * `frame` - Number of the frame.
    pub fn output(&self, plan: &Plan, access: Access, frame: u64) -> PortResource<'_> {
        match self.stored(plan, access, frame) {
            Stored::Texture(texture) => texture_port(&texture.image, &texture.image.view),
            Stored::Buffer(buffer) => PortResource::Buffer(buffer),
        }
    }

    /// Whether an input reads a previous frame that was never drawn.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan of the frame.
    /// * `access` - What a pass reads or writes.
    /// * `frame` - Number of the frame.
    pub fn is_empty(&self, plan: &Plan, access: Access, frame: u64) -> bool {
        let creator = &plan.resources[access.resource].created_by;
        access.previous && self.histories[creator].since == frame
    }

    /// The texture or the buffer behind a resource, in a frame. A history has two,
    /// which take turns: one is written while the other holds the previous frame.
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan of the frame.
    /// * `access` - What a pass reads or writes.
    /// * `frame` - Number of the frame.
    fn stored(&self, plan: &Plan, access: Access, frame: u64) -> &Stored {
        let resource = &plan.resources[access.resource];
        match (resource.slot, resource.desc) {
            (Slot::Shared(slot), ResourceDesc::Texture(_)) => &self.textures[slot].1,
            (Slot::Shared(slot), ResourceDesc::Buffer(_)) => &self.buffers[slot].1,
            (Slot::History, _) => {
                let history = &self.histories[&resource.created_by];
                &history.copies[usize::from(frame.is_multiple_of(2) != access.previous)]
            }
        }
    }
}

/// Gives a texture to a pass.
///
/// # Arguments
///
/// * `image` - The texture.
/// * `view` - The part of it that the pass uses.
fn texture_port<'a>(image: &'a Image, view: &'a TextureView) -> PortResource<'a> {
    PortResource::Texture {
        view,
        format: image.texture.format(),
        size: [image.texture.width(), image.texture.height()],
    }
}

/// Takes what it can from what is already allocated, and creates the rest.
///
/// # Arguments
///
/// * `needed` - What is needed.
/// * `old` - What is already there.
/// * `create` - Creates what is missing.
fn reuse<D: Copy + PartialEq>(
    needed: &[D],
    old: &[(D, Stored)],
    create: impl Fn(&D) -> Stored,
) -> Vec<(D, Stored)> {
    let mut available: Vec<_> = old.iter().collect();
    let mut find = |desc: &D| {
        let position = available.iter().position(|(other, _)| other == desc)?;
        Some(available.swap_remove(position).1.clone())
    };
    needed
        .iter()
        .map(|desc| (*desc, find(desc).unwrap_or_else(|| create(desc))))
        .collect()
}

/// Creates one of the two copies of a resource that is read one frame later.
///
/// # Arguments
///
/// * `device` - The card.
/// * `resource` - The resource.
fn create_history(device: &Device, resource: &crate::graph::Resource) -> Stored {
    let (step, output) = &resource.created_by;
    let label = format!("{}.{output}", step.node);
    match &resource.desc {
        ResourceDesc::Texture(slot) => create_texture(device, &label, slot),
        ResourceDesc::Buffer(size) => create_buffer(device, &label, *size),
    }
}

/// Creates a texture, with the views that passes use.
///
/// # Arguments
///
/// * `device` - The card.
/// * `label` - Name for the debugging tools.
/// * `slot` - Its format, size and usages.
fn create_texture(device: &Device, label: &str, slot: &TextureSlot) -> Stored {
    let [width, height] = slot.size;
    let texture = device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: slot.format,
        usage: slot.usage,
        view_formats: &[],
    });
    let view = texture.create_view(&TextureViewDescriptor::default());
    let read = if slot.format.is_combined_depth_stencil_format() {
        texture.create_view(&TextureViewDescriptor {
            aspect: TextureAspect::DepthOnly,
            ..TextureViewDescriptor::default()
        })
    } else {
        view.clone()
    };
    Stored::Texture(Box::new(StoredTexture {
        image: Image { texture, view },
        read,
    }))
}

/// Creates a buffer.
///
/// # Arguments
///
/// * `device` - The card.
/// * `label` - Name for the debugging tools.
/// * `size` - Size, in bytes.
fn create_buffer(device: &Device, label: &str, size: u64) -> Stored {
    Stored::Buffer(device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size,
        usage: BUFFER_USAGES,
        mapped_at_creation: false,
    }))
}
