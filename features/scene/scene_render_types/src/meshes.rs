use crate::{GpuImage, GpuMaterial, ImageKey, Level, MaterialKey, Occluder};
use bytemuck::{Pod, Zeroable};
use engine_api::ecs::{Entity, Resource};
use glam::Vec3;
use render_api::wgpu::Buffer;
use scene_types::Transparency;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// Everything there is to draw.
#[derive(Resource)]
#[resource(id = "scene.batches")]
pub struct SceneMeshes {
    /// One [`InstanceData`] for each object.
    pub instances: Buffer,
    /// The object of each instance.
    pub entities: Arc<Vec<Entity>>,
    /// Around each instance, in the world.
    pub bounds: Arc<Vec<Sphere>>,
    /// Which [version](GpuMesh::levels) of its mesh each instance shows. The last ones can be left out: they show the
    /// whole mesh.
    pub levels: Vec<u8>,
    pub batches: Vec<Batch>,
    /// What is seen through and [shown](Batch::shown): the place of its batch, and its instance. The furthest ones
    /// are first.
    pub blended: Vec<(usize, u32)>,
    pub uploads: Uploads,
}

/// Around an object.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
}

/// What the batches use, by revision of the assets, or by origin for those that change in place.
/// The next frame takes it from here instead of sending it again.
#[derive(Default)]
pub struct Uploads {
    pub meshes: HashMap<u64, Arc<GpuMesh>>,
    pub images: HashMap<ImageKey, Arc<GpuImage>>,
    pub materials: HashMap<MaterialKey, Arc<GpuMaterial>>,
    /// By name of the asset. They stay until what replaces them is sent.
    pub named_meshes: HashMap<String, Arc<GpuMesh>>,
    pub named_materials: HashMap<String, Arc<GpuMaterial>>,
}

/// Objects with the same mesh and material, drawn together.
#[derive(Clone)]
pub struct Batch {
    pub mesh: Arc<GpuMesh>,
    pub material: Arc<GpuMaterial>,
    /// Which part of [`SceneMeshes::instances`].
    pub instances: Range<u32>,
    /// Those that are in the image, even behind others. The rest can still have a shadow.
    pub visible: Vec<Range<u32>>,
    /// Those that the eye may see: the ones above, without most of those that others hide.
    pub shown: Vec<Range<u32>>,
    /// A negative scale turned them inside out, so the front of their triangles is on
    /// the other side.
    pub mirrored: bool,
}

pub struct GpuMesh {
    /// Holds [`Vertex`](scene_types::Vertex).
    pub vertices: Buffer,
    /// Holds `u32`: those of the whole mesh, then those of its lighter versions.
    pub indices: Buffer,
    /// Of the whole mesh.
    pub index_count: u32,
    /// The whole mesh, then its lighter versions. Empty while there are none.
    pub levels: Arc<[Level]>,
    /// What it hides. `None` if that is not known.
    pub occluder: Option<Arc<Occluder>>,
    /// Around the vertices.
    pub bounds: Sphere,
    /// The [origin](engine_api::Assets::origin) of the asset, which stays the same while its vertices change in
    /// place.
    pub revision: u64,
    /// How many [edits](scene_types::Mesh::edits) of the asset are in the vertices.
    pub edits: u64,
}

impl GpuMesh {
    /// The triangles of a version, as a part of the indices.
    ///
    /// # Arguments
    ///
    /// * `level` - Which one. 0 is the whole mesh.
    pub fn triangles(&self, level: u8) -> Range<u32> {
        let level = self.levels.get(usize::from(level));
        level.map_or(0..self.index_count, |level| level.indices.clone())
    }
}

impl Batch {
    /// Whether what is behind shows through.
    pub fn is_blended(&self) -> bool {
        self.material.transparency == Transparency::Blended
    }
}

impl SceneMeshes {
    /// Which version of its mesh an instance shows.
    ///
    /// # Arguments
    ///
    /// * `instance` - Its place among the [instances](Self::instances).
    pub fn level(&self, instance: u32) -> u8 {
        self.levels.get(instance as usize).copied().unwrap_or(0)
    }

    /// Cuts instances where the version to show changes. Gives each part with its version.
    ///
    /// # Arguments
    ///
    /// * `instances` - Their places among the [instances](Self::instances).
    pub fn by_level(&self, instances: Range<u32>) -> impl Iterator<Item = (Range<u32>, u8)> {
        let mut start = instances.start;
        std::iter::from_fn(move || {
            let level = (start < instances.end).then(|| self.level(start))?;
            let mut next = start + 1..instances.end;
            let end = next.find(|it| self.level(*it) != level);
            let part = start..end.unwrap_or(instances.end);
            start = part.end;
            Some((part, level))
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct InstanceData {
    /// Place of the object, as the three first rows of its matrix.
    pub rows: [[f32; 4]; 3],
    /// Bit of its layer.
    pub layer: u32,
}
