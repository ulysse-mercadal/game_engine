//! Repairs a mesh: what is left alone, almost gone, bent or open.

mod degenerate;
mod holes;
mod split;

pub use degenerate::DissolveDegenerate;
pub use holes::FillHoles;
pub(crate) use holes::next_around_hole;
pub use split::{SplitConcave, SplitNonPlanar};

use crate::common::{agreeing, selected, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{CrossedLines, Kept, Selection, collapse, flatten};
use modeling_types::{Operation, OperationError};

/// How far from its plane a vertex can be for a face to be flat, in meters.
const FLAT: f32 = 1e-6;

/// Removes what is alone among what is selected.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.delete_loose")]
pub struct DeleteLoose {
    /// Vertices without an edge.
    pub vertices: bool,
    /// Edges without a face.
    pub edges: bool,
    /// Faces that share no edge with another one.
    pub faces: bool,
}

impl Default for DeleteLoose {
    fn default() -> Self {
        Self {
            vertices: true,
            edges: true,
            faces: false,
        }
    }
}

impl DeleteLoose {
    /// What stays. An edge that is only alone once its face is gone leaves with it, and so does a
    /// vertex.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `selection` - What is selected.
    fn kept(&self, mesh: &EditMesh, selection: &Selection) -> Kept {
        let topology = Topology::new(mesh);
        let is_alone = |edge: u32| topology.edge_corners(edge).len() < 2;
        let keeps_face = |face: u32| {
            let is_gone = self.faces && selection.faces[face as usize];
            !(is_gone && mesh.face(face).edges().all(is_alone))
        };
        let faces: Vec<_> = (0..mesh.count(Domain::Face) as u32)
            .map(keeps_face)
            .collect();
        let keeps_edge = |edge: u32| {
            let is_gone = self.edges && selection.edges[edge as usize];
            !is_gone || topology.edge_faces(edge).any(|face| faces[face as usize])
        };
        let edges: Vec<_> = (0..mesh.count(Domain::Edge) as u32)
            .map(keeps_edge)
            .collect();
        let keeps_vertex = |vertex: u32| {
            let is_gone = self.vertices && selection.vertices[vertex as usize];
            let mut around = topology.vertex_edges(vertex).iter();
            !is_gone || around.any(|edge| edges[*edge as usize])
        };
        let vertices = (0..mesh.count(Domain::Vertex) as u32).map(keeps_vertex);
        Kept {
            vertices: vertices.collect(),
            edges,
            faces,
        }
    }
}

impl Operation for DeleteLoose {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let kept = self.kept(mesh, &selected(mesh)?);
        match kept.is_all() {
            true => Err(OperationError::new("nothing is alone in the selection")),
            false => Ok(kept.of(mesh)),
        }
    }
}

/// Removes the triangles of the selected faces that matter the least for the shape. The border of
/// the selection stays.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.decimate")]
pub struct DecimateSelected {
    /// How many of the triangles stay, from 0 to 1.
    pub ratio: f32,
}

impl Default for DecimateSelected {
    fn default() -> Self {
        Self { ratio: 0.5 }
    }
}

impl Operation for DecimateSelected {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let ratio = self.ratio.clamp(0.0, 1.0);
        let takes = |face: u32| selection.faces[face as usize];
        Ok(agreeing(collapse(mesh, ratio, false, takes)))
    }
}

/// Makes one face of the selected ones that are almost in the same plane, and straightens the
/// lines between them.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.dissolve_flat")]
pub struct DissolveFlat {
    /// The largest angle between faces that become one, in radians.
    pub angle: f32,
    /// The lines that can be between them.
    pub crossed: CrossedLines,
}

impl Default for DissolveFlat {
    fn default() -> Self {
        Self {
            angle: 5_f32.to_radians(),
            crossed: CrossedLines::default(),
        }
    }
}

impl Operation for DissolveFlat {
    /// What is between a selected face and another one stays.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let is_inside = |faces: &mut dyn Iterator<Item = u32>| {
            let faces: Vec<_> = faces.map(|face| selection.faces[face as usize]).collect();
            faces.contains(&true) != faces.contains(&false) || faces.is_empty()
        };
        let takes = |domain, element: u32| {
            let is_inside = match domain {
                Domain::Vertex => is_inside(&mut topology.vertex_faces(element)),
                _ => is_inside(&mut topology.edge_faces(element)),
            };
            is_inside && selection.list(domain)[element as usize]
        };
        let angle = self.angle.max(0.0);
        Ok(agreeing(flatten(mesh, angle, self.crossed, takes)))
    }
}

/// Moves the vertices of the selected faces to make each face flat. Faces that share vertices
/// pull them each on their side, so more iterations give a better result.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.make_planar")]
pub struct MakePlanar {
    /// How far vertices go: 0 does nothing, 1 goes all the way.
    pub factor: f32,
    /// How many times it is done.
    pub repeat: u32,
}

impl Default for MakePlanar {
    fn default() -> Self {
        Self {
            factor: 1.0,
            repeat: 1,
        }
    }
}

impl Operation for MakePlanar {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let faces = selection.elements(Domain::Face);
        let faces: Vec<_> = faces.filter(|face| mesh.face(*face).len() > 3).collect();
        let factor = match self.factor.is_nan() {
            true => 0.0,
            false => self.factor.clamp(0.0, 1.0),
        };
        let mut mesh = mesh.clone();
        for _ in 0..self.repeat.min(1000) {
            if flatten_once(&mut mesh, &faces, factor) < FLAT {
                break;
            }
        }
        Ok(mesh)
    }
}

/// Moves the vertices of faces towards the planes of these faces. Returns how far the one that went
/// the farthest was from there.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - The faces.
/// * `factor` - How far they go, from 0 to 1.
fn flatten_once(mesh: &mut EditMesh, faces: &[u32], factor: f32) -> f32 {
    let mut moves = vec![(Vec3::ZERO, 0.0_f32); mesh.count(Domain::Vertex)];
    for face in faces {
        let corners = mesh.face(*face);
        let vertices = corners.vertices();
        let points = vertices.clone().map(|vertex| mesh.position(vertex));
        let normal = newell_normal(points).normalize_or_zero();
        let center = mesh.face_center(*face);
        for vertex in vertices {
            let height = (mesh.position(vertex) - center).dot(normal);
            let (sum, count) = &mut moves[vertex as usize];
            *sum -= normal * height;
            *count += 1.0;
        }
    }
    let mut farthest = 0.0_f32;
    let moves = mesh.positions_mut().iter_mut().zip(moves);
    for (position, (sum, count)) in moves.filter(|(_, (_, count))| *count > 0.0) {
        *position += sum * factor / count;
        farthest = farthest.max(sum.length() / count);
    }
    farthest
}
