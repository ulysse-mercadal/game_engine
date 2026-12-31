use super::{Chosen, between};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{FaceWeight, WeightedNormals};
use modeling_types::{Operation, OperationError};

const MOST_TIMES: u32 = 100;

/// Makes light see the vertices of the selected faces as these faces alone do. The faces around, such
/// as those of a bevel, then make a smooth way between flat ones.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.normals_from_faces")]
pub struct NormalsFromFaces {
    /// Leaves the other side of sharp edges as it is.
    pub keeps_sharp: bool,
}

impl Operation for NormalsFromFaces {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let mut chosen = Chosen::of(mesh)?;
        let topology = &chosen.topology;
        if !chosen.selection.faces.contains(&true) {
            return Err(OperationError::new("no face is selected"));
        }
        let (parts, count) = match self.keeps_sharp {
            true => (mesh.smooth_parts(topology), mesh.count(Domain::Corner)),
            false => (mesh.corner_vertices(), mesh.count(Domain::Vertex)),
        };
        let part = |corner: u32| parts[corner as usize];
        let faces = face_normals(mesh);
        let is_taken = |corner: &&u32| {
            let face = topology.corner_face(**corner);
            chosen.selection.faces[face as usize]
        };
        let normals = chosen.corners.iter().filter(is_taken).map(|corner| {
            let normal = faces[topology.corner_face(*corner) as usize];
            (part(*corner), normal * mesh.corner_angle(topology, *corner))
        });
        let normals = sums(count, normals);
        let corners = 0..parts.len() as u32;
        let around = corners.filter(|corner| normals[part(*corner) as usize] != Vec3::ZERO);
        chosen.corners = around.collect();
        Ok(chosen.with(mesh, |corner| normals[part(corner) as usize]))
    }
}

/// Gives the same direction to all the selected corners of a vertex, even across a sharp edge.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.merge_normals")]
pub struct MergeNormals;

impl Operation for MergeNormals {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let chosen = Chosen::of(mesh)?;
        let normals = mesh.corner_normals(&chosen.topology);
        let parts = chosen.corners.iter().map(|corner| {
            let amount = mesh.corner_angle(&chosen.topology, *corner);
            let normal = normals[*corner as usize] * amount;
            (mesh.corner_vertex(*corner), normal)
        });
        let merged = sums(mesh.count(Domain::Vertex), parts);
        Ok(chosen.with(mesh, |corner| {
            let merged = merged[mesh.corner_vertex(corner) as usize];
            merged.normalize_or(normals[corner as usize])
        }))
    }
}

/// Gives to each selected corner the direction of its own face, as if every edge was sharp.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.split_normals")]
pub struct SplitNormals;

impl Operation for SplitNormals {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let chosen = Chosen::of(mesh)?;
        let faces = face_normals(mesh);
        Ok(chosen.with(mesh, |corner| {
            faces[chosen.topology.corner_face(corner) as usize]
        }))
    }
}

/// Makes light see a mix of the faces around each selected vertex, where some count more.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.average_normals")]
pub struct AverageNormals {
    /// What makes a face count more.
    pub by: FaceWeight,
    /// How much more it counts than the next one, beside its number. 1 only looks at the numbers.
    pub ratio: f32,
    /// Faces whose numbers are closer than this count the same.
    pub closer_than: f32,
    /// Light still stops at sharp edges and at flat faces.
    pub keeps_sharp: bool,
}

impl Default for AverageNormals {
    fn default() -> Self {
        Self {
            by: FaceWeight::Area,
            ratio: 1.0,
            closer_than: 0.01,
            keeps_sharp: false,
        }
    }
}

impl Operation for AverageNormals {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let chosen = Chosen::of(mesh)?;
        let weighted = WeightedNormals {
            by: self.by,
            ratio: self.ratio,
            closer_than: self.closer_than,
            keeps_sharp: self.keeps_sharp,
            uses_strength: false,
        };
        let normals = weighted.of(mesh, &chosen.topology);
        Ok(chosen.with(mesh, |corner| normals[corner as usize]))
    }
}

/// Makes the directions that light sees closer to those of the vertices around.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.smooth_normals")]
pub struct SmoothNormals {
    /// How far they go each time, from 0 to 1.
    pub strength: f32,
    /// How many times.
    pub repeat: u32,
}

impl Default for SmoothNormals {
    fn default() -> Self {
        Self {
            strength: 0.5,
            repeat: 1,
        }
    }
}

impl Operation for SmoothNormals {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if !self.strength.is_finite() {
            return Err(OperationError::new("the strength is not a number"));
        }
        let chosen = Chosen::of(mesh)?;
        let vertices = mesh.corner_vertices();
        let mut normals = mesh.corner_normals(&chosen.topology);
        for _ in 0..self.repeat.min(MOST_TIMES) {
            let count = mesh.count(Domain::Vertex);
            let mut own = sums(count, vertices.iter().copied().zip(normals.iter().copied()));
            for normal in &mut own {
                *normal = normal.normalize_or_zero();
            }
            let sides = mesh.edges().iter().flat_map(|[a, b]| [[*a, *b], [*b, *a]]);
            let around = sums(count, sides.map(|[one, other]| (one, own[other as usize])));
            for corner in &chosen.corners {
                let normal = &mut normals[*corner as usize];
                let to = around[vertices[*corner as usize] as usize];
                *normal = between(*normal, to, self.strength);
            }
        }
        Ok(chosen.with(mesh, |corner| normals[corner as usize]))
    }
}

/// The direction of each face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn face_normals(mesh: &EditMesh) -> Vec<Vec3> {
    let faces = 0..mesh.count(Domain::Face) as u32;
    faces.map(|face| mesh.face_normal(face)).collect()
}

/// Adds the directions that have the same number.
///
/// # Arguments
///
/// * `count` - How many numbers there are.
/// * `directions` - The directions, each with its number.
fn sums(count: usize, directions: impl Iterator<Item = (u32, Vec3)>) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; count];
    for (number, direction) in directions {
        sums[number as usize] += direction;
    }
    sums
}
