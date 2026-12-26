use crate::elements::{fills, found_edges, found_faces, lines, normals, points};
use bytemuck::{Pod, Zeroable};
use edit_mesh_types::{Domain, EditableMesh, StoredMesh};
use engine_api::Assets;
use engine_api::ecs::{Definition, Resource};
use glam::Mat4;
use mesh_tools_types::Selection;
use modeling_types::{EditedMesh, Findings, MeshDetails};
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{Buffer, BufferUsages, Device};
use render_api::{ExtractContext, Extractor, RenderError};
use scene_types::GlobalTransform;
use std::sync::Arc;

/// The mesh that is edited, on the GPU. `None` if there is none.
#[derive(Resource, Default)]
#[resource(id = "modeling_view.cage")]
pub struct Cage(pub Option<CageBuffers>);

pub struct CageBuffers {
    /// Revision of the mesh, what the user selects and what they see of it.
    source: (u64, Domain, MeshDetails),
    /// What was looked for in the mesh.
    findings: Option<Arc<Findings>>,
    /// Holds a [`CageUniform`].
    pub uniform: Buffer,
    pub fills: Option<Elements>,
    pub lines: Option<Elements>,
    pub points: Option<Elements>,
    /// They are drawn as lines, with a direction in place of their end.
    pub normals: Option<Elements>,
    /// The faces to color, in triangles.
    pub found_faces: Option<Elements>,
    /// The edges to color, drawn as lines.
    pub found_edges: Option<Elements>,
}

impl CageBuffers {
    /// Whether these were made for the same findings.
    ///
    /// # Arguments
    ///
    /// * `findings` - The findings.
    fn has(&self, findings: Option<&Arc<Findings>>) -> bool {
        self.findings.as_ref().map(Arc::as_ptr) == findings.map(Arc::as_ptr)
    }
}

pub struct Elements {
    pub buffer: Buffer,
    pub count: u32,
}

/// The same as `Cage` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct CageUniform {
    place: [[f32; 4]; 4],
    scale: f32,
    /// How much of what is behind the surface is shown.
    behind: f32,
    /// In meters.
    normal_length: f32,
    padding: f32,
}

pub struct ExtractCage;

impl Extractor for ExtractCage {
    fn provides(&self) -> Definition {
        Definition::resource::<Cage>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let old = ctx.inputs.remove::<Cage>().and_then(|cage| cage.0);
        let cage = update(ctx, old);
        ctx.inputs.insert(Cage(cage));
        Ok(())
    }
}

/// Prepares the cage of the mesh that is edited. `None` if there is none. The elements are
/// kept if neither the mesh, nor the kind of the elements that the user selects, nor what they see of it has
/// changed.
///
/// # Arguments
///
/// * `ctx` - What gives access to the world and to the card.
/// * `old` - The cage of the last frame.
fn update(ctx: &ExtractContext, old: Option<CageBuffers>) -> Option<CageBuffers> {
    let edited = ctx.settings.get::<EditedMesh>()?;
    let mesh = ctx.world.get::<EditableMesh>(edited.object)?;
    let place = ctx.world.get::<GlobalTransform>(edited.object)?;
    let assets = ctx.world.resource::<Assets>()?;
    let (mesh, revision) = assets.get_with_revision::<StoredMesh>(&mesh.path)?;
    let uniform = CageUniform {
        place: Mat4::from(place.affine).to_cols_array_2d(),
        scale: edited.scale,
        behind: if edited.sees_through { 0.4 } else { 0.0 },
        normal_length: edited.details.normal_length,
        padding: 0.0,
    };
    let details = MeshDetails {
        normal_length: 0.0,
        ..edited.details
    };
    let source = (revision, edited.selects, details);
    if let Some(old) = old.filter(|old| old.source == source && old.has(edited.findings.as_ref())) {
        let bytes = bytemuck::bytes_of(&uniform);
        ctx.queue.write_buffer(&old.uniform, 0, bytes);
        return Some(old);
    }
    let selection = Selection::of(&mesh.0);
    let findings = edited.findings.as_deref();
    let findings = findings.filter(|findings| findings.is_for(&mesh.0));
    let faces = findings.map(|findings| found_faces(&mesh.0, findings));
    let edges = findings.map(|findings| found_edges(&mesh.0, findings));
    let device = ctx.device;
    Some(CageBuffers {
        source,
        uniform: device.create_buffer_init(&BufferInitDescriptor {
            label: Some("cage"),
            contents: bytemuck::bytes_of(&uniform),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        }),
        fills: upload(device, &fills(&mesh.0, &selection)),
        lines: upload(
            device,
            &lines(&mesh.0, &selection, edited.selects, &details),
        ),
        points: upload(device, &points(&mesh.0, &selection, edited.selects)),
        normals: upload(device, &normals(&mesh.0, &details)),
        found_faces: upload(device, &faces.unwrap_or_default()),
        found_edges: upload(device, &edges.unwrap_or_default()),
        findings: edited.findings.clone(),
    })
}

/// `None` if there is nothing to draw, or too much for the card.
///
/// # Arguments
///
/// * `device` - The card.
/// * `elements` - The elements to send.
fn upload<T: Pod>(device: &Device, elements: &[T]) -> Option<Elements> {
    let contents: &[u8] = bytemuck::cast_slice(elements);
    let largest = device.limits().max_buffer_size;
    if contents.is_empty() || contents.len() as u64 > largest {
        return None;
    }
    Some(Elements {
        buffer: device.create_buffer_init(&BufferInitDescriptor {
            label: Some("cage"),
            contents,
            usage: BufferUsages::VERTEX,
        }),
        count: elements.len() as u32,
    })
}
