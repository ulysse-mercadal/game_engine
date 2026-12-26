use crate::precision;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{MeshRays, in_parallel};
use modeling_types::{Findings, MeshCheck, OperationError};

/// Finds the faces that go through others of the same mesh. Those that only touch, or that are in the same
/// plane, are not found.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "check.crossings")]
pub struct Crossings;

impl MeshCheck for Crossings {
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError> {
        let rays = MeshRays::whole(mesh);
        let closest = precision(mesh);
        let topology = Topology::new(mesh);
        let crossed = in_parallel(mesh.edges().len(), |edge| {
            crossed(mesh, &rays, closest, edge)
        });
        let mut values = vec![0.0; mesh.count(Domain::Face)];
        for (edge, crossed) in (0..).zip(crossed) {
            if crossed.is_empty() {
                continue;
            }
            for face in crossed.into_iter().chain(topology.edge_faces(edge)) {
                values[face as usize] = 1.0;
            }
        }
        Ok(Findings {
            domain: Domain::Face,
            values,
        })
    }
}

/// The faces that an edge goes through. Those that have one of its ends do not count.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `rays` - Finds its faces.
/// * `closest` - What is closer only touches.
/// * `edge` - The edge.
fn crossed(mesh: &EditMesh, rays: &MeshRays, closest: f32, edge: usize) -> Vec<u32> {
    let ends = mesh.edges()[edge];
    let [start, end] = ends.map(|end| mesh.position(end));
    let along = end - start;
    let hits = rays.all_hits(start, along, 0.0..1.0).into_iter();
    let crossed = hits.filter(|hit| {
        let depth = along.dot(mesh.face_normal(hit.face)).abs();
        let is_through = depth * hit.distance.min(1.0 - hit.distance) > closest;
        let is_linked = |face: u32| mesh.face(face).vertices().any(|it| ends.contains(&it));
        is_through
            && !is_linked(hit.face)
            && !is_on_side(mesh, hit.face, start + along * hit.distance, closest)
    });
    crossed.map(|hit| hit.face).collect()
}

/// Whether a place is on a side of a face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
/// * `place` - The place.
/// * `closest` - How far from the side it still is on it.
fn is_on_side(mesh: &EditMesh, face: u32, place: Vec3, closest: f32) -> bool {
    let mut corners = mesh.face(face).indices();
    corners.any(|corner| {
        let ends = mesh.edges()[mesh.corner_edge(corner) as usize];
        let [start, end] = ends.map(|end| mesh.position(end));
        let along = end - start;
        let share = (place - start).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
        start.lerp(end, share.clamp(0.0, 1.0)).distance(place) <= closest
    })
}
