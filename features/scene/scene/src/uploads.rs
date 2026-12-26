use crate::compressor::Compressor;
use crate::images::{missing_areas, update_image, upload_blocks, upload_image};
use crate::lightener::Lightener;
use crate::mipmaps::Mipmapper;
use bytemuck::{bytes_of, cast_slice};
use engine_api::Assets;
use render_api::Sending;
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindingResource, BufferUsages,
    Device, Queue,
};
use scene_render_types::{
    GpuImage, GpuMaterial, GpuMesh, IMAGE_COUNT, ImageKey, ImageRole, Levels, MaterialKey,
    MaterialUniform, Occluder, Sphere, Uploads, material_layout,
};
use scene_types::{Image, Material, Mesh, Transparency, Vertex};
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

/// Sends assets to the GPU, unless the frame before already did.
pub struct Uploader<'a> {
    device: &'a Device,
    queue: &'a Queue,
    sending: Sending,
    /// What the frame before used. What is still there at the end is freed.
    old: Uploads,
    used: Uploads,
    layout: BindGroupLayout,
    workers: Workers<'a>,
}

/// What makes other versions of the assets. They are kept from one frame to the next.
pub struct Workers<'a> {
    /// Made once, when the first image is sent.
    pub mipmapper: &'a mut Option<Mipmapper>,
    pub lightener: &'a mut Lightener,
    pub compressor: &'a mut Compressor,
}

impl<'a> Uploader<'a> {
    /// Starts a frame.
    ///
    /// # Arguments
    ///
    /// * `device` - The device.
    /// * `queue` - Where to send what goes to the card.
    /// * `sending` - How much can be sent in this frame.
    /// * `old` - What the frame before used.
    /// * `workers` - What makes other versions of the assets.
    pub fn new(
        device: &'a Device,
        queue: &'a Queue,
        sending: Sending,
        old: Uploads,
        workers: Workers<'a>,
    ) -> Self {
        Self {
            device,
            queue,
            sending,
            old,
            used: Uploads::default(),
            layout: material_layout(device),
            workers,
        }
    }

    /// The mesh to draw for this name, sent to the card if it is not there yet. If it
    /// has to wait, it is the one that it replaces, or `None` if there was none. Also
    /// `None` if there is no such mesh, or if it is too large for the card.
    ///
    /// # Arguments
    ///
    /// * `assets` - The assets.
    /// * `name` - Name of the asset.
    pub fn mesh(&mut self, assets: &Assets, name: &str) -> Option<Arc<GpuMesh>> {
        if let Some(known) = self.used.named_meshes.get(name) {
            return Some(known.clone());
        }
        let largest = self.device.limits().max_buffer_size;
        let mesh = assets.get::<Mesh>(name);
        let mesh = mesh.filter(|mesh| largest_buffer(mesh) <= largest)?;
        let origin = assets.origin::<Mesh>(name)?;
        let (used, old) = (&mut self.used.meshes, &mut self.old.meshes);
        let mut sent = share(used, old, origin, || {
            let is_allowed = self.sending.allows(mesh_size(mesh));
            is_allowed.then(|| upload_mesh(self.device, name, mesh, origin))
        });
        if let Some(sent) = &mut sent
            && let Some(updated) = update_mesh(self.queue, &mut self.sending, sent, mesh)
        {
            *sent = Arc::new(updated);
            used.insert(origin, sent.clone());
        }
        if let Some(sent) = &mut sent
            && sent.levels.is_empty()
            && let Some(levels) =
                self.workers
                    .lightener
                    .levels(origin, mesh, &mut self.sending, largest)
        {
            *sent = Arc::new(with_levels(self.device, (name, mesh), sent, levels));
            used.insert(origin, sent.clone());
        }
        let (named, before) = (&mut self.used.named_meshes, &self.old.named_meshes);
        keep(named, before, name, sent)
    }

    /// A material, plain white if there is no such one. While some of its images wait,
    /// it is the one that it replaces, or else has a white pixel in the place of those
    /// that wait. Even if the material is already there, its images are marked as used.
    ///
    /// # Arguments
    ///
    /// * `assets` - The assets.
    /// * `name` - Name of the asset.
    pub fn material(&mut self, assets: &Assets, name: &str) -> Arc<GpuMaterial> {
        if let Some(known) = self.used.named_materials.get(name) {
            return known.clone();
        }
        let nothing = Material::default();
        let material = assets.get_with_revision::<Material>(name);
        let (material, revision) = material.unwrap_or((&nothing, 0));
        let slots = slots(material).map(|slot| self.find(assets, slot));
        let images = slots.map(|slot| self.image(slot));
        let is_whole = images.iter().all(Option::is_some);
        let before = self.old.named_materials.get(name);
        let shown = match before.filter(|_| !is_whole) {
            Some(before) => before.clone(),
            None => self.create_material(name, (material, revision), slots, images),
        };
        let named = &mut self.used.named_materials;
        named.insert(name.to_owned(), shown.clone());
        shown
    }

    /// Makes a material, or finds the same one. An image that waits is replaced by a
    /// white pixel.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the asset.
    /// * `material` - The material.
    /// * `revision` - Revision of the asset.
    /// * `slots` - What to put in the place of each image.
    /// * `images` - The images, if they are on the card.
    fn create_material(
        &mut self,
        name: &str,
        (material, revision): (&Material, u64),
        mut slots: [Slot; IMAGE_COUNT],
        images: [Option<Arc<GpuImage>>; IMAGE_COUNT],
    ) -> Arc<GpuMaterial> {
        let mut sent = Vec::with_capacity(IMAGE_COUNT);
        for (slot, image) in slots.iter_mut().zip(images) {
            let image = image.or_else(|| {
                *slot = slot.without_image();
                self.image(*slot)
            });
            sent.extend(image);
        }
        let key = MaterialKey {
            revision,
            images: sent.iter().map(|image| image.texture.clone()).collect(),
        };
        let uniform = describe(material, &slots);
        let (used, old) = (&mut self.used.materials, &mut self.old.materials);
        let shared = share(used, old, key, || {
            Some(GpuMaterial {
                group: create_group(self.device, &self.layout, name, &uniform, &sent),
                double_sided: material.double_sided,
                transparency: material.transparency,
            })
        });
        shared.expect("it does not wait")
    }

    /// Finds an image that the card accepts. The slot is empty if there is none.
    ///
    /// # Arguments
    ///
    /// * `assets` - The assets.
    /// * `name` - Name of the asset.
    /// * `role` - What it holds.
    fn find<'b>(&self, assets: &'b Assets, (name, role): (Option<&str>, ImageRole)) -> Slot<'b> {
        let largest = self.device.limits().max_texture_dimension_2d;
        let image =
            name.and_then(|name| Some((assets.get::<Image>(name)?, assets.origin::<Image>(name)?)));
        let image = image.filter(|(image, _)| image.size().iter().all(|side| *side <= largest));
        let (image, origin) = image.unzip();
        let origin = origin.unwrap_or(0);
        Slot {
            key: ImageKey { origin, role },
            image,
        }
    }

    /// An image that is on the card. `None` if it has to wait. When it changed, the
    /// texture shows it as it was until the new pixels can go. A compressed one is replaced then, since a part of it
    /// cannot change.
    ///
    /// # Arguments
    ///
    /// * `slot` - The image.
    fn image(&mut self, slot: Slot) -> Option<Arc<GpuImage>> {
        let (device, queue) = (self.device, self.queue);
        let mipmapper = &mut *self.workers.mipmapper;
        let create_mipmapper = || Mipmapper::new(device);
        let (used, old) = (&mut self.used.images, &mut self.old.images);
        let mut sent = share(used, old, slot.key, || {
            let size = slot.image.map_or(0, |image| image.pixels().len());
            if !self.sending.allows(size as u64) {
                return None;
            }
            let mipmapper = mipmapper.get_or_insert_with(create_mipmapper);
            let role = slot.key.role;
            let image = upload_image(device, queue, mipmapper, slot.image, role);
            Some(image)
        })?;
        let Some(image) = slot.image else {
            return Some(sent);
        };
        let is_compressed = sent.texture.format().is_compressed();
        let missing = missing_areas(&sent, image, is_compressed);
        let size: usize = missing.iter().map(|area| area.pixel_count() * 4).sum();
        if size > 0 && self.sending.allows(size as u64) {
            let mipmapper = mipmapper.get_or_insert_with(create_mipmapper);
            if is_compressed {
                let whole = upload_image(device, queue, mipmapper, Some(image), slot.key.role);
                sent = Arc::new(whole);
                used.insert(slot.key, sent.clone());
            } else {
                update_image(device, queue, mipmapper, &sent, image, &missing);
            }
        }
        let compressor = &mut *self.workers.compressor;
        if !sent.texture.format().is_compressed()
            && let Some(blocks) = compressor.blocks(slot.key, image, &mut self.sending)
        {
            sent = Arc::new(upload_blocks(device, queue, &sent, &blocks));
            used.insert(slot.key, sent.clone());
        }
        Some(sent)
    }

    /// What was used, and whether something waits.
    pub fn finish(self) -> (Uploads, Sending) {
        let Workers {
            lightener,
            compressor,
            ..
        } = self.workers;
        lightener.end_frame(|origin| self.used.meshes.contains_key(&origin));
        compressor.end_frame(|image| self.used.images.contains_key(image));
        (self.used, self.sending)
    }
}

/// Takes a value from this frame, else from the frame before, else creates it if it can be sent
/// now.
///
/// # Arguments
///
/// * `used` - What this frame uses.
/// * `old` - What the frame before used.
/// * `key` - What makes the value different from the others.
/// * `create` - Makes the value. `None` if it has to wait.
fn share<K: Eq + Hash + Clone, T>(
    used: &mut HashMap<K, Arc<T>>,
    old: &mut HashMap<K, Arc<T>>,
    key: K,
    create: impl FnOnce() -> Option<T>,
) -> Option<Arc<T>> {
    if let Some(value) = used.get(&key) {
        return Some(value.clone());
    }
    let value = old.remove(&key).or_else(|| create().map(Arc::new))?;
    used.insert(key, value.clone());
    Some(value)
}

/// Remembers what this name shows: what was sent, else the same as in the frame before.
///
/// # Arguments
///
/// * `used` - What this frame uses.
/// * `old` - What the frame before used.
/// * `name` - Name of the asset.
/// * `sent` - What was sent, if it did not have to wait.
fn keep<T>(
    used: &mut HashMap<String, Arc<T>>,
    old: &HashMap<String, Arc<T>>,
    name: &str,
    sent: Option<Arc<T>>,
) -> Option<Arc<T>> {
    let shown = sent.or_else(|| old.get(name).cloned())?;
    used.insert(name.to_owned(), shown.clone());
    Some(shown)
}

/// Names of the images in the order of the layout, and what they hold.
///
/// # Arguments
///
/// * `material` - The material.
fn slots(material: &Material) -> [(Option<&str>, ImageRole); IMAGE_COUNT] {
    let images = &material.images;
    [
        (images.color.as_deref(), ImageRole::Color),
        (images.roughness_metallic.as_deref(), ImageRole::Numbers),
        (images.normal.as_deref(), ImageRole::Normals),
        (images.occlusion.as_deref(), ImageRole::Numbers),
        (images.emission.as_deref(), ImageRole::Color),
    ]
}

/// An image that a material uses.
#[derive(Clone, Copy)]
struct Slot<'a> {
    key: ImageKey,
    /// Plain white if absent.
    image: Option<&'a Image>,
}

impl Slot<'_> {
    fn without_image(self) -> Self {
        Self {
            key: ImageKey {
                origin: 0,
                ..self.key
            },
            image: None,
        }
    }
}

/// The lowest opacity that is read from an image where nothing is seen through: a compressed one is not exact.
const LEAST_WHOLE: f32 = 254.0 / 255.0;

/// The numbers of a material. An image that is missing changes nothing, except that
/// nothing glows, since the color of the light is not known.
///
/// # Arguments
///
/// * `material` - The material.
/// * `slots` - The images that are there.
fn describe(material: &Material, slots: &[Slot; IMAGE_COUNT]) -> MaterialUniform {
    let [_, _, normal, _, emission] = slots;
    let has_lost_emission = material.images.emission.is_some() && emission.image.is_none();
    MaterialUniform {
        color: material.color.to_array(),
        roughness: material.roughness,
        emission: match has_lost_emission {
            true => [0.0; 3],
            false => material.emission.to_array(),
        },
        metallic: material.metallic,
        opacity: material.opacity,
        cutoff: match material.transparency {
            Transparency::None => 0.0,
            Transparency::Holes(cutoff) => cutoff.max(0.0) * LEAST_WHOLE,
            Transparency::Blended => -1.0,
        },
        relief: normal.image.map_or(0.0, |_| material.relief),
        occlusion: material.occlusion,
    }
}

/// Size of the largest of the two buffers of a mesh, in bytes.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn largest_buffer(mesh: &Mesh) -> u64 {
    size_of_val(mesh.vertices()).max(size_of_val(mesh.indices())) as u64
}

/// Size of a mesh on the card, in bytes.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn mesh_size(mesh: &Mesh) -> u64 {
    (size_of_val(mesh.vertices()) + size_of_val(mesh.indices())) as u64
}

/// Sends a mesh.
///
/// # Arguments
///
/// * `device` - The device.
/// * `name` - Name of the asset.
/// * `mesh` - The mesh.
/// * `origin` - Origin of the asset.
fn upload_mesh(device: &Device, name: &str, mesh: &Mesh, origin: u64) -> GpuMesh {
    let buffer = |contents, usage| {
        device.create_buffer_init(&BufferInitDescriptor {
            label: Some(name),
            contents,
            usage,
        })
    };
    GpuMesh {
        vertices: buffer(
            cast_slice(mesh.vertices()),
            BufferUsages::VERTEX | BufferUsages::COPY_DST,
        ),
        indices: buffer(cast_slice(mesh.indices()), BufferUsages::INDEX),
        index_count: mesh.indices().len() as u32,
        levels: Arc::default(),
        occluder: Occluder::new(mesh).map(Arc::new),
        bounds: bounds(mesh),
        revision: origin,
        edits: mesh.edits(),
    }
}

/// Sends the lighter versions of a mesh, and returns it with them.
///
/// # Arguments
///
/// * `device` - The device.
/// * `name` - Name of the asset.
/// * `mesh` - The mesh.
/// * `sent` - What is on the card.
/// * `levels` - Every version of the mesh.
fn with_levels(
    device: &Device,
    (name, mesh): (&str, &Mesh),
    sent: &GpuMesh,
    levels: Levels,
) -> GpuMesh {
    GpuMesh {
        vertices: sent.vertices.clone(),
        indices: device.create_buffer_init(&BufferInitDescriptor {
            label: Some(name),
            contents: cast_slice(&levels.indices),
            usage: BufferUsages::INDEX,
        }),
        occluder: Occluder::with_levels(mesh, &levels).map(Arc::new),
        levels: levels.all.into(),
        ..*sent
    }
}

/// Sends the vertices that changed since the last time. The lighter versions of before do not fit them. `None` if there are none, or if they have to wait.
///
/// # Arguments
///
/// * `queue` - Where to send what goes to the card.
/// * `sending` - How much can be sent in this frame.
/// * `sent` - What is on the card.
/// * `mesh` - The mesh.
fn update_mesh(
    queue: &Queue,
    sending: &mut Sending,
    sent: &GpuMesh,
    mesh: &Mesh,
) -> Option<GpuMesh> {
    let changed = match sent.edits == mesh.edits() {
        true => return None,
        false => mesh.changed_since(sent.edits),
    };
    let count: usize = changed.iter().map(Range::len).sum();
    if !sending.allows((count * size_of::<Vertex>()) as u64) {
        return None;
    }
    for part in changed {
        let start = part.start * size_of::<Vertex>();
        let bytes = cast_slice(&mesh.vertices()[part]);
        queue.write_buffer(&sent.vertices, start as u64, bytes);
    }
    Some(GpuMesh {
        vertices: sent.vertices.clone(),
        indices: sent.indices.clone(),
        index_count: sent.index_count,
        levels: Arc::default(),
        occluder: Occluder::new(mesh).map(Arc::new),
        bounds: bounds(mesh),
        revision: sent.revision,
        edits: mesh.edits(),
    })
}

/// A sphere around a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn bounds(mesh: &Mesh) -> Sphere {
    let [low, high] = mesh.bounds().unwrap_or_default();
    Sphere {
        center: low.midpoint(high),
        radius: low.distance(high) / 2.0,
    }
}

/// What the shaders read for a material.
///
/// # Arguments
///
/// * `device` - The device.
/// * `layout` - What they expect.
/// * `name` - Name of the asset.
/// * `uniform` - The numbers of the material.
/// * `images` - Its images, in the order of the layout.
fn create_group(
    device: &Device,
    layout: &BindGroupLayout,
    name: &str,
    uniform: &MaterialUniform,
    images: &[Arc<GpuImage>],
) -> BindGroup {
    let buffer = device.create_buffer_init(&BufferInitDescriptor {
        label: Some(name),
        contents: bytes_of(uniform),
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
