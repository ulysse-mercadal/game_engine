//! Computes the vertices of bent meshes.

use crate::bend::Content;
use bytemuck::{Pod, Zeroable, cast_slice};
use glam::{Affine3A, Mat4, Vec3};
use render_api::ExtractContext;
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor, BufferUsages,
    CommandEncoder, ComputePassDescriptor, ComputePipeline, ComputePipelineDescriptor, Device,
    Limits, Queue, include_wgsl,
};
use scene_render_types::{DeformedMesh, GpuMesh, Sphere};
use skeleton_types::Influences;
use std::sync::Arc;

/// Vertices that the shader does at once.
const AT_ONCE: u32 = 64;
/// How many buffers the shader uses.
const BUFFERS: u32 = 4;

pub struct Bender {
    pipeline: ComputePipeline,
    limits: Limits,
}

/// A mesh as it was made, and what pulls it.
pub struct Source {
    vertices: Buffer,
    influences: Buffer,
    indices: Buffer,
    index_count: u32,
    vertex_count: u32,
    /// See [`Influences::boxes`].
    boxes: Vec<Option<[Vec3; 2]>>,
    origin: u64,
}

/// The mesh of one object.
pub struct Shape {
    mesh: Arc<GpuMesh>,
    source: Arc<Source>,
    /// Those that it was bent with.
    moves: Vec<Affine3A>,
    buffer: Buffer,
    group: BindGroup,
}

/// Same layout as in WGSL.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Pull {
    bones: [u32; 4],
    weights: [f32; 4],
}

impl Bender {
    /// What bends meshes on the graphics card. `None` if it can only draw.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    pub fn new(device: &Device) -> Option<Self> {
        let limits = device.limits();
        let can_compute = limits.max_storage_buffers_per_shader_stage >= BUFFERS
            && limits.max_compute_workgroup_size_x >= AT_ONCE
            && limits.max_compute_invocations_per_workgroup >= AT_ONCE;
        can_compute.then(|| {
            let shader = device.create_shader_module(include_wgsl!("bend.wgsl"));
            let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some("bend meshes"),
                layout: None,
                module: &shader,
                entry_point: Some("bend"),
                compilation_options: Default::default(),
                cache: None,
            });
            Self { pipeline, limits }
        })
    }

    /// Sends a mesh and what pulls it. `None` if it is too large for the card, or has
    /// to wait.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What decides how much can be sent in a frame.
    /// * `content` - The mesh and what pulls it.
    pub fn send(&self, ctx: &mut ExtractContext, content: &Content) -> Option<Source> {
        let (mesh, influences) = (content.mesh, content.influences);
        let pulls = influences.all().iter().map(|influence| Pull {
            bones: influence.bones,
            weights: influence.weights,
        });
        let pulls: Vec<_> = pulls.collect();
        let contents: [&[u8]; 3] = [
            cast_slice(mesh.vertices()),
            cast_slice(&pulls),
            cast_slice(mesh.indices()),
        ];
        let sizes = contents.map(|content| content.len() as u64);
        let [vertices, pulls, indices] = sizes;
        let most = self.limits.max_storage_buffer_binding_size;
        let count = mesh.vertices().len() as u32;
        let is_too_large = vertices.max(pulls) > most
            || indices > self.limits.max_buffer_size
            || count.div_ceil(AT_ONCE) > self.limits.max_compute_workgroups_per_dimension;
        if is_too_large || !ctx.sending.allows(sizes.iter().sum()) {
            return None;
        }
        let buffer = |contents, usage| {
            ctx.device.create_buffer_init(&BufferInitDescriptor {
                label: Some(content.name),
                contents,
                usage,
            })
        };
        Some(Source {
            vertices: buffer(contents[0], BufferUsages::STORAGE),
            influences: buffer(contents[1], BufferUsages::STORAGE),
            indices: buffer(contents[2], BufferUsages::INDEX),
            index_count: mesh.indices().len() as u32,
            vertex_count: count,
            boxes: influences.boxes(mesh, content.skeleton.bones.len()),
            origin: content.origin,
        })
    }

    /// Room for the mesh of an object. It is not bent yet.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    /// * `source` - The mesh, as it was sent.
    /// * `moves` - How each bone moves the vertices. Only their number counts here.
    pub fn shape(&self, device: &Device, source: Arc<Source>, moves: &[Affine3A]) -> Shape {
        let buffer = |size, usage| {
            device.create_buffer(&BufferDescriptor {
                label: Some("bent mesh"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let usage = BufferUsages::STORAGE | BufferUsages::VERTEX;
        let vertices = buffer(source.vertices.size(), usage);
        let size = moves_size(moves);
        let buffer = buffer(size, BufferUsages::STORAGE | BufferUsages::COPY_DST);
        let buffers = [&source.vertices, &source.influences, &buffer, &vertices];
        let entries = (0..).zip(buffers).map(|(binding, buffer)| BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("bent mesh"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries.collect::<Vec<_>>(),
        });
        let mesh = Arc::new(GpuMesh {
            vertices,
            indices: source.indices.clone(),
            index_count: source.index_count,
            levels: Arc::default(),
            occluder: None,
            bounds: Sphere::default(),
            revision: source.origin,
            edits: 0,
        });
        Shape {
            mesh,
            source,
            moves: Vec::new(),
            buffer,
            group,
        }
    }

    /// Bends the mesh again, if something moved.
    ///
    /// # Arguments
    ///
    /// * `queue` - Where to send the moves.
    /// * `encoder` - Where to add the work of the card.
    /// * `shape` - The mesh of the object.
    /// * `moves` - How each bone moves the vertices.
    pub fn bend(
        &self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        shape: &mut Shape,
        moves: &[Affine3A],
    ) {
        if shape.moves == moves {
            return;
        }
        shape.moves = moves.to_vec();
        shape.mesh = Arc::new(GpuMesh {
            vertices: shape.mesh.vertices.clone(),
            indices: shape.mesh.indices.clone(),
            levels: shape.mesh.levels.clone(),
            occluder: None,
            bounds: around(&shape.source.boxes, moves),
            ..*shape.mesh
        });
        let matrices: Vec<_> = moves.iter().map(|it| Mat4::from(*it)).collect();
        let columns: Vec<_> = matrices.iter().map(Mat4::to_cols_array).collect();
        queue.write_buffer(&shape.buffer, 0, cast_slice(&columns));
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("bend meshes"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &shape.group, &[]);
        pass.dispatch_workgroups(shape.source.vertex_count.div_ceil(AT_ONCE), 1, 1);
    }
}

impl Shape {
    /// The bent mesh to draw. Bones that disagree on which side is out fold the mesh,
    /// which has no good side then, so most of them decide.
    pub fn deformed(&self) -> DeformedMesh {
        let turned = self
            .moves
            .iter()
            .filter(|it| it.matrix3.determinant() < 0.0);
        DeformedMesh {
            mesh: self.mesh.clone(),
            is_mirrored: turned.count() * 2 > self.moves.len(),
        }
    }

    /// Whether it can still be used for an object.
    ///
    /// # Arguments
    ///
    /// * `source` - The mesh, as it was sent.
    /// * `moves` - How each bone moves the vertices.
    pub fn fits(&self, source: &Arc<Source>, moves: &[Affine3A]) -> bool {
        Arc::ptr_eq(&self.source, source) && self.buffer.size() == moves_size(moves)
    }
}

/// The size in bytes of the buffer of the moves.
///
/// # Arguments
///
/// * `moves` - How each bone moves the vertices.
fn moves_size(moves: &[Affine3A]) -> u64 {
    (moves.len() * size_of::<Mat4>()) as u64
}

/// A sphere around the bent mesh.
///
/// # Arguments
///
/// * `boxes` - The corners around the vertices that each bone pulls.
/// * `moves` - How each bone moves the vertices.
fn around(boxes: &[Option<[Vec3; 2]>], moves: &[Affine3A]) -> Sphere {
    let [low, high] = Influences::bounds(boxes, moves).unwrap_or_default();
    Sphere {
        center: low.midpoint(high),
        radius: low.distance(high) / 2.0,
    }
}
