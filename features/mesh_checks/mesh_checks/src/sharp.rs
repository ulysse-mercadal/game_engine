use crate::badness;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::angle_between;
use modeling_types::{Findings, MeshCheck};

/// Finds the edges where the surface almost folds over itself, which break or look bad.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[component(id = "check.sharp_edges")]
pub struct SharpEdges {
    /// How much the surface can turn at an edge, in degrees.
    pub angle: f32,
}

impl Default for SharpEdges {
    fn default() -> Self {
        Self { angle: 120.0 }
    }
}

impl MeshCheck for SharpEdges {
    fn find(&self, mesh: &EditMesh) -> Findings {
        let topology = Topology::new(mesh);
        let faces = 0..mesh.count(Domain::Face) as u32;
        let normals: Vec<_> = faces.map(|face| mesh.face_normal(face)).collect();
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let values = edges.map(|edge| {
            let mut sides = topology.edge_faces(edge).map(|face| normals[face as usize]);
            let [Some(one), Some(other), None] = [sides.next(), sides.next(), sides.next()] else {
                return 0.0;
            };
            badness(angle_between(one, other).to_degrees(), self.angle, 180.0)
        });
        Findings {
            domain: Domain::Edge,
            values: values.collect(),
        }
    }
}
