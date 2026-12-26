use crate::badness;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::angle_between;
use modeling_types::{Findings, MeshCheck};
use std::f32::consts::PI;

/// Finds the faces that are not flat: they do not look the same once they are cut in triangles.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[component(id = "check.bent_faces")]
pub struct BentFaces {
    /// How much a corner can turn away from the rest of its face, in degrees.
    pub angle: f32,
}

impl Default for BentFaces {
    fn default() -> Self {
        Self { angle: 5.0 }
    }
}

impl MeshCheck for BentFaces {
    fn find(&self, mesh: &EditMesh) -> Findings {
        const WORST: f32 = 90.0;
        let faces = 0..mesh.count(Domain::Face) as u32;
        let values = faces.map(|face| badness(bend(mesh, face).to_degrees(), self.angle, WORST));
        Findings {
            domain: Domain::Face,
            values: values.collect(),
        }
    }
}

/// The largest angle between a face and the plane of one of its corners, in radians.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
fn bend(mesh: &EditMesh, face: u32) -> f32 {
    let normal = mesh.face_normal(face);
    let points: Vec<Vec3> = mesh
        .face(face)
        .vertices()
        .map(|it| mesh.position(it))
        .collect();
    let count = points.len();
    let angles = (0..count).map(|index| {
        let corner = points[index];
        let before = points[(index + count - 1) % count] - corner;
        let after = points[(index + 1) % count] - corner;
        let angle = angle_between(after.cross(before), normal);
        angle.min(PI - angle)
    });
    angles.fold(0.0, f32::max)
}
