//! Textures and buffers behind the resources of a plan.

use crate::graph::{Access, Plan, ResourceDesc, Slot, StepId, TextureSlot};
use render_api::PortResource;
use render_api::wgpu::{
    Buffer, BufferDescriptor, BufferUsages, Device, Extent3d, Texture, TextureDescriptor,
    TextureDimension, TextureFormat, TextureView, TextureViewDescriptor,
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
    Texture(Image),
    Buffer(Buffer),
}

/// The pass that creates a resource, and the name of its output.
type Creator = (StepId, String);

#[derive(Default)]
pub struct Memory {
    textures: Vec<(TextureSlot, Stored)>,
    buffers: Vec<(u64, Stored)>,
    /// Two copies: one is written while the other holds the previous frame.
    histories: HashMap<Creator, (ResourceDesc, [Stored; 2])>,
}

impl Memory {
    /// Allocates what a plan needs. What fits is taken from `old`, which keeps the
    /// histories when something else in the pipeline changes.
    pub fn new(device: &Device, plan: &Plan, old: &Self) -> Self {
        let texture = |slot: &TextureSlot| create_texture(device, "shared", slot);
        let buffer = |size: &u64| create_buffer(device, "shared", *size);
        let histories = plan.resources.iter();
        let histories = histories.filter(|resource| resource.slot == Slot::History);
        Self {
            textures: reuse(&plan.textures, &old.textures, texture),
            buffers: reuse(&plan.buffers, &old.buffers, buffer),
            histories: histories
                .map(|resource| {
                    let copies = match old.histories.get(&resource.created_by) {
                        Some((desc, copies)) if *desc == resource.desc => copies.clone(),
                        _ => [(); 2].map(|()| create_history(device, resource)),
                    };
                    (resource.created_by.clone(), (resource.desc, copies))
                })
                .collect(),
        }
    }

    /// The image behind a resource, if it is a texture.
    pub fn image(&self, plan: &Plan, access: Access, frame: u64) -> Option<&Image> {
        match self.stored(plan, access, frame) {
            Stored::Texture(image) => Some(image),
            Stored::Buffer(_) => None,
        }
    }

    pub fn port(&self, plan: &Plan, access: Access, frame: u64) -> PortResource<'_> {
        match self.stored(plan, access, frame) {
            Stored::Texture(Image { texture, view }) => PortResource::Texture {
                view,
                format: texture.format(),
                size: [texture.width(), texture.height()],
            },
            Stored::Buffer(buffer) => PortResource::Buffer(buffer),
        }
    }

    fn stored(&self, plan: &Plan, access: Access, frame: u64) -> &Stored {
        let resource = &plan.resources[access.resource];
        match (resource.slot, resource.desc) {
            (Slot::Shared(slot), ResourceDesc::Texture(_)) => &self.textures[slot].1,
            (Slot::Shared(slot), ResourceDesc::Buffer(_)) => &self.buffers[slot].1,
            (Slot::History, _) => {
                let (_, copies) = &self.histories[&resource.created_by];
                &copies[usize::from(frame.is_multiple_of(2) != access.previous)]
            }
        }
    }
}

/// Format of a resource, if it is a texture.
pub fn format(plan: &Plan, access: Access) -> Option<TextureFormat> {
    match plan.resources[access.resource].desc {
        ResourceDesc::Texture(texture) => Some(texture.format),
        ResourceDesc::Buffer(_) => None,
    }
}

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

fn create_history(device: &Device, resource: &crate::graph::Resource) -> Stored {
    let (step, output) = &resource.created_by;
    let label = format!("{}.{output}", step.node);
    match &resource.desc {
        ResourceDesc::Texture(slot) => create_texture(device, &label, slot),
        ResourceDesc::Buffer(size) => create_buffer(device, &label, *size),
    }
}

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
    Stored::Texture(Image { texture, view })
}

fn create_buffer(device: &Device, label: &str, size: u64) -> Stored {
    Stored::Buffer(device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size,
        usage: BUFFER_USAGES,
        mapped_at_creation: false,
    }))
}
