use crate::precision;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{MeshRays, faces_to_turn, in_parallel};
use modeling_types::{Findings, MeshCheck, OperationError};
use std::collections::BTreeSet;

/// Finds the faces that look inside of their shape: they cannot be seen from outside. The faces around a hollow
/// in a closed shape are right when they look at the hollow.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "check.inward_faces")]
pub struct InwardFaces;

impl MeshCheck for InwardFaces {
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError> {
        let mut turns = faces_to_turn(mesh, |_| true);
        if turns.contains(&true) && is_closed(mesh) {
            let rays = MeshRays::whole(mesh);
            let closest = precision(mesh);
            turns = in_parallel(turns.len(), |face| {
                turns[face] && !sees_outside(mesh, &rays, closest, face as u32)
            });
        }
        Ok(Findings {
            domain: Domain::Face,
            values: turns.into_iter().map(f32::from).collect(),
        })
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

/// Whether what is in front of a face of a closed mesh is empty: from there, one goes through as many faces to
/// come in as to go out.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `rays` - Finds its faces.
/// * `closest` - What is closer only touches the face.
/// * `face` - The face.
fn sees_outside(mesh: &EditMesh, rays: &MeshRays, closest: f32, face: u32) -> bool {
    /// Away from the axes, since many shapes have an edge right in front of the middle of a face.
    const ASIDE: Vec3 = Vec3::new(0.0531, 0.0297, 0.0713);
    let direction = mesh.face_normal(face) + ASIDE;
    let hits = rays.all_hits(mesh.face_center(face), direction, closest..f32::INFINITY);
    let faces = hits.into_iter().map(|hit| hit.face);
    let faces: BTreeSet<_> = faces.filter(|other| *other != face).collect();
    faces.len() % 2 == 0
}
