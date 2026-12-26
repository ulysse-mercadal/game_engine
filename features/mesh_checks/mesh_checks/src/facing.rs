use crate::precision;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{MeshRays, faces_to_turn, in_parallel, parts};
use modeling_types::{Findings, MeshCheck, OperationError};
use std::collections::BTreeSet;

/// Finds the faces that look inside of their shape: they cannot be seen from outside. A closed shape that is
/// inside of another one can be a hollow, whose faces look at its middle. There, the faces that are found are
/// those that look at the matter, as long as they are not more than half of them.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "check.inward_faces")]
pub struct InwardFaces;

impl MeshCheck for InwardFaces {
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError> {
        let mut turns = faces_to_turn(mesh, |_| true);
        if turns.contains(&true) && is_closed(mesh) {
            let hollows = hollows(mesh, &turns);
            let wrong = turns.iter().zip(hollows);
            turns = wrong.map(|(turn, is_hollow)| *turn != is_hollow).collect();
        }
        Ok(Findings {
            domain: Domain::Face,
            values: turns.into_iter().map(f32::from).collect(),
        })
    }
}

/// Whether each face of a closed mesh is a part of a hollow: a shape that is inside of another one, and whose
/// faces look at its middle, at least half of them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `turns` - Whether each face looks at the middle of its shape.
fn hollows(mesh: &EditMesh, turns: &[bool]) -> Vec<bool> {
    let rays = MeshRays::whole(mesh);
    let closest = precision(mesh);
    let parts = face_parts(mesh);
    let mut votes = vec![Votes::default(); mesh.count(Domain::Vertex)];
    for (part, turns) in parts.iter().zip(turns) {
        let votes = &mut votes[*part as usize];
        votes.faces += 1;
        votes.turned += u32::from(*turns);
    }
    let is_inside = in_parallel(parts.len(), |face| {
        let can_be = votes[parts[face] as usize].can_be_hollow();
        can_be && is_inside(mesh, &rays, closest, face as u32, turns[face])
    });
    for (part, is_inside) in parts.iter().zip(is_inside) {
        votes[*part as usize].inside += u32::from(is_inside);
    }
    let parts = parts.into_iter();
    parts.map(|part| votes[part as usize].is_hollow()).collect()
}

/// For each face, the part of the mesh that it belongs to: the number of one of its vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn face_parts(mesh: &EditMesh) -> Vec<u32> {
    let parts = parts(mesh);
    let first = mesh.faces().filter_map(|face| face.vertices().next());
    first.map(|vertex| parts[vertex as usize]).collect()
}

/// What the faces of a shape say of it.
#[derive(Clone, Copy, Debug, Default)]
struct Votes {
    faces: u32,
    /// Those that look at the middle of the shape.
    turned: u32,
    /// Those that are inside of another shape.
    inside: u32,
}

impl Votes {
    fn can_be_hollow(self) -> bool {
        self.turned * 2 >= self.faces
    }

    fn is_hollow(self) -> bool {
        self.can_be_hollow() && self.inside * 2 > self.faces
    }
}

/// Whether each edge of a mesh has a face on both sides.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn is_closed(mesh: &EditMesh) -> bool {
    let topology = Topology::new(mesh);
    let mut edges = 0..mesh.count(Domain::Edge) as u32;
    edges.all(|edge| topology.edge_corners(edge).len() == 2)
}

/// Whether what is around a closed shape is the matter of another one, at one of its faces: from there, one goes
/// through an odd number of faces to come out.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `rays` - Finds its faces.
/// * `closest` - What is closer only touches the face.
/// * `face` - The face.
/// * `is_turned` - Whether the face looks at the middle of its shape.
fn is_inside(mesh: &EditMesh, rays: &MeshRays, closest: f32, face: u32, is_turned: bool) -> bool {
    /// Away from the axes, since many shapes have an edge right in front of the middle of a face.
    const ASIDE: Vec3 = Vec3::new(0.0531, 0.0297, 0.0713);
    let normal = mesh.face_normal(face);
    let outside = if is_turned { -normal } else { normal } + ASIDE;
    let hits = rays.all_hits(mesh.face_center(face), outside, closest..f32::INFINITY);
    let faces = hits.into_iter().map(|hit| hit.face);
    let faces: BTreeSet<_> = faces.filter(|other| *other != face).collect();
    faces.len() % 2 == 1
}
