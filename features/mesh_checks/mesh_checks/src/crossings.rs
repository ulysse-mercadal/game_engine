use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::{MeshRays, in_parallel};
use modeling_types::{Findings, MeshCheck};

/// Finds the faces that go through others of the same mesh.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "check.crossings")]
pub struct Crossings;

/// A part of an edge that is too short to matter, for faces that only touch not to be found.
const TOUCH: f32 = 1e-4;

impl MeshCheck for Crossings {
    fn find(&self, mesh: &EditMesh) -> Findings {
        let rays = MeshRays::whole(mesh);
        let topology = Topology::new(mesh);
        let crossed = in_parallel(mesh.edges().len(), |edge| crossed(mesh, &rays, edge));
        let mut values = vec![0.0; mesh.count(Domain::Face)];
        for (edge, crossed) in (0..).zip(crossed) {
            if crossed.is_empty() {
                continue;
            }
            for face in crossed.into_iter().chain(topology.edge_faces(edge)) {
                values[face as usize] = 1.0;
            }
        }
        Findings {
            domain: Domain::Face,
            values,
        }
    }
}

/// The faces that an edge goes through. Those that have one of its ends do not count.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `rays` - Finds its faces.
/// * `edge` - The edge.
fn crossed(mesh: &EditMesh, rays: &MeshRays, edge: usize) -> Vec<u32> {
    let ends = mesh.edges()[edge];
    let [start, end] = ends.map(|end| mesh.position(end));
    let mut crossed = Vec::new();
    let mut from = TOUCH;
    while let Some(hit) = rays.hit(start, end - start, from..1.0 - TOUCH) {
        let face = mesh.face(hit.face);
        if !face.vertices().any(|vertex| ends.contains(&vertex)) {
            crossed.push(hit.face);
        }
        from = hit.distance + TOUCH;
    }
    crossed
}
