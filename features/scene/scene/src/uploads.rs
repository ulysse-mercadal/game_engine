use crate::images::upload_image;
use crate::mipmaps::Mipmapper;
use bytemuck::{bytes_of, cast_slice};
use engine_api::Assets;
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindingResource, BufferUsages,
    Device, Queue,
};
use scene_types::render::{
    GpuImage, GpuMaterial, GpuMesh, IMAGE_COUNT, ImageKey, MaterialKey, MaterialUniform, Uploads,
    material_layout,
};
use scene_types::{Image, Material, Mesh};
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

/// Sends assets to the GPU, unless the frame before already did.
pub struct Uploader<'a> {
    device: &'a Device,
    queue: &'a Queue,
    /// What the frame before used. What is still there at the end is freed.
    old: Uploads,
    used: Uploads,
    layout: BindGroupLayout,
    mipmapper: Option<Mipmapper>,
}

impl<'a> Uploader<'a> {
    pub fn new(device: &'a Device, queue: &'a Queue, old: Uploads) -> Self {
        Self {
            device,
            queue,
            old,
            used: Uploads::default(),
            layout: material_layout(device),
            mipmapper: None,
        }
    }

    /// `None` if there is no such mesh.
    pub fn mesh(&mut self, assets: &Assets, name: &str) -> Option<Arc<GpuMesh>> {
        let (mesh, revision) = assets.get_with_revision::<Mesh>(name)?;
        let (used, old) = (&mut self.used.meshes, &mut self.old.meshes);
        Some(share(used, old, revision, || {
            upload_mesh(self.device, name, mesh)
        }))
    }

    /// A plain white material if there is no such one.
    pub fn material(&mut self, assets: &Assets, name: &str) -> Arc<GpuMaterial> {
        let nothing = Material::default();
        let material = assets.get_with_revision::<Material>(name);
        let (material, revision) = material.unwrap_or((&nothing, 0));
        let slots = slots(material).map(|slot| Slot::find(assets, slot));
        let key = MaterialKey {
            revision,
            images: slots.map(|slot| slot.key),
        };
        // Even if the material is already there, its images are still in use.
        let images = slots.map(|slot| self.image(slot));
        let (used, old) = (&mut self.used.materials, &mut self.old.materials);
        share(used, old, key, || GpuMaterial {
            group: create_group(self.device, &self.layout, name, material, &images),
            double_sided: material.double_sided,
        })
    }

    fn image(&mut self, slot: Slot) -> Arc<GpuImage> {
        let (used, old) = (&mut self.used.images, &mut self.old.images);
        share(used, old, slot.key, || {
            let mipmapper = self
                .mipmapper
                .get_or_insert_with(|| Mipmapper::new(self.device));
            let (device, queue) = (self.device, self.queue);
            upload_image(device, queue, mipmapper, slot.image, slot.key.is_color)
        })
    }

    pub fn finish(self) -> Uploads {
        self.used
    }
}

/// Takes a value from this frame, else from the frame before, else creates it.
fn share<K: Eq + Hash + Copy, T>(
    used: &mut HashMap<K, Arc<T>>,
    old: &mut HashMap<K, Arc<T>>,
    key: K,
    create: impl FnOnce() -> T,
) -> Arc<T> {
    let value = used.entry(key);
    let value = value.or_insert_with(|| old.remove(&key).unwrap_or_else(|| Arc::new(create())));
    value.clone()
}

/// Names of the images in the order of the layout, and whether they are colors.
fn slots(material: &Material) -> [(Option<&str>, bool); IMAGE_COUNT] {
    let images = &material.images;
    [
        (images.color.as_deref(), true),
        (images.roughness_metallic.as_deref(), false),
        (images.normal.as_deref(), false),
        (images.occlusion.as_deref(), false),
        (images.emission.as_deref(), true),
    ]
}

/// An image that a material uses.
#[derive(Clone, Copy)]
struct Slot<'a> {
    key: ImageKey,
    /// Plain white if absent.
    image: Option<&'a Image>,
}

impl<'a> Slot<'a> {
    fn find(assets: &'a Assets, (name, is_color): (Option<&str>, bool)) -> Self {
        let found = name.and_then(|name| assets.get_with_revision::<Image>(name));
        let (image, revision) = found.unzip();
        let revision = revision.unwrap_or(0);
        Self {
            key: ImageKey { revision, is_color },
            image,
        }
    }
}

fn upload_mesh(device: &Device, name: &str, mesh: &Mesh) -> GpuMesh {
    let buffer = |contents, usage| {
        device.create_buffer_init(&BufferInitDescriptor {
            label: Some(name),
            contents,
            usage,
        })
    };
    GpuMesh {
        vertices: buffer(cast_slice(mesh.vertices()), BufferUsages::VERTEX),
        indices: buffer(cast_slice(mesh.indices()), BufferUsages::INDEX),
        index_count: mesh.indices().len() as u32,
    }
}

fn create_group(
    device: &Device,
    layout: &BindGroupLayout,
    name: &str,
    material: &Material,
    images: &[Arc<GpuImage>],
) -> BindGroup {
    let has_normals = material.images.normal.is_some();
    let uniform = MaterialUniform {
        color: material.color.to_array(),
        roughness: material.roughness,
        emission: material.emission.to_array(),
        metallic: material.metallic,
        opacity: material.opacity,
        cutoff: material.cutoff.unwrap_or(0.0),
        relief: if has_normals { material.relief } else { 0.0 },
        padding: 0.0,
    };
    let buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some(name),
        contents: bytes_of(&uniform),
        usage: BufferUsages::UNIFORM,
    });
    let images = images.iter().flat_map(|image| {
        let view = BindingResource::TextureView(&image.view);
        [view, BindingResource::Sampler(&image.sampler)]
    });
    let resources = [buffer.as_entire_binding()].into_iter().chain(images);
    let entries = (0..).zip(resources);
    let entries = entries.map(|(binding, resource)| BindGroupEntry { binding, resource });
    device.create_bind_group(&BindGroupDescriptor {
        label: Some(name),
        layout,
        entries: &entries.collect::<Vec<_>>(),
    })
}
