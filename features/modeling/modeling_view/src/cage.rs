use crate::elements::{fills, found_edges, found_faces, lines, normals, points};
use bytemuck::{Pod, Zeroable};
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh, names};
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
    /// The mesh, what the user selects and what they see of it.
    source: (Arc<EditMesh>, Domain, MeshDetails),
    /// Holds a [`CageUniform`].
    pub uniform: Buffer,
    pub fills: Option<Elements>,
    pub lines: Option<Elements>,
    pub points: Option<Elements>,
    /// They are drawn as lines, with a direction in place of their end.
    pub normals: Option<Elements>,
    pub found: FoundBuffers,
}

/// Where something was found in the mesh. It is kept while only the selection changes.
#[derive(Default)]
pub struct FoundBuffers {
    /// The mesh, and what was looked for in it. `None` if nothing was.
    source: Option<(Arc<EditMesh>, Arc<Findings>)>,
    /// The faces to color, in triangles.
    pub faces: Option<Elements>,
    /// The edges to color, drawn as lines.
    pub edges: Option<Elements>,
}

impl FoundBuffers {
    /// Prepares what was found.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    /// * `mesh` - The mesh.
    /// * `findings` - What was found in it. It may be from before a change.
    fn new(device: &Device, mesh: &Arc<EditMesh>, findings: Option<&Arc<Findings>>) -> Self {
        let Some(findings) = findings.filter(|findings| findings.is_for(mesh)) else {
            return Self::default();
        };
        Self {
            source: Some((mesh.clone(), findings.clone())),
            faces: upload(device, &found_faces(mesh, findings)),
            edges: upload(device, &found_edges(mesh, findings)),
        }
    }

    /// Whether these were made for the same findings.
    ///
    /// # Arguments
    ///
    /// * `findings` - The findings.
    fn has(&self, findings: Option<&Arc<Findings>>) -> bool {
        let old = self.source.as_ref().map(|(_, findings)| findings);
        old.map(Arc::as_ptr) == findings.map(Arc::as_ptr)
    }

    /// Whether these can be drawn over a mesh, whatever is selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn is_for(&self, mesh: &EditMesh) -> bool {
        self.source.as_ref().is_some_and(|(old, _)| {
            let hides_same = |domain| {
                let hidden = |mesh: &EditMesh| {
                    mesh.values::<bool>(domain, names::HIDDEN)
                        .map(<[bool]>::to_vec)
                };
                hidden(old) == hidden(mesh)
            };
            [Domain::Edge, Domain::Face].into_iter().all(hides_same) && old.looks_like(mesh)
        })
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
    let mesh = assets.get::<StoredMesh>(&mesh.path)?;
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
    let source = (mesh.0.clone(), edited.selects, details);
    let findings = edited.findings.as_ref();
    let findings = findings.filter(|findings| findings.is_for(&mesh.0));
    let is_current = |old: &CageBuffers| {
        Arc::ptr_eq(&old.source.0, &source.0)
            && (old.source.1, old.source.2) == (source.1, source.2)
            && old.found.has(findings)
    };
    let (old, outdated) = match old {
        Some(old) if is_current(&old) => (Some(old), None),
        old => (None, old),
    };
    if let Some(old) = old {
        let bytes = bytemuck::bytes_of(&uniform);
        ctx.queue.write_buffer(&old.uniform, 0, bytes);
        return Some(old);
    }
    let selection = Selection::of(&mesh.0);
    let device = ctx.device;
    let found = outdated.map(|old| old.found);
    let found = found.filter(|found| found.has(findings) && found.is_for(&mesh.0));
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
        found: found.unwrap_or_else(|| FoundBuffers::new(device, &mesh.0, findings)),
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
