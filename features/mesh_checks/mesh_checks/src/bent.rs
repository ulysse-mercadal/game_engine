use crate::{MARGIN, badness};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::angle_between;
use modeling_types::{Findings, MeshCheck, OperationError};
use std::f32::consts::{FRAC_PI_2, PI};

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
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError> {
        const WORST: f32 = 90.0;
        let faces = 0..mesh.count(Domain::Face) as u32;
        let values =
            faces.map(|face| badness(bend(mesh, face).to_degrees(), self.angle + MARGIN, WORST));
        Ok(Findings {
            domain: Domain::Face,
            values: values.collect(),
        })
    }
}

/// The largest angle between a face and the plane of one of its corners, in radians. It is a right angle for a
/// face that crosses itself so much that it does not look anywhere.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
fn bend(mesh: &EditMesh, face: u32) -> f32 {
    /// What a corner that is almost straight has less than. It has no plane.
    const STRAIGHT: f32 = 1e-3;
    let points: Vec<Vec3> = mesh
        .face(face)
        .vertices()
        .map(|it| mesh.position(it))
        .collect();
    let count = points.len();
    let corners = (0..count).filter_map(|index| {
        let corner = points[index];
        let before = points[(index + count - 1) % count] - corner;
        let after = points[(index + 1) % count] - corner;
        let across = after.cross(before);
        let is_straight = across.length() <= STRAIGHT * after.length() * before.length();
        (!is_straight).then_some(across)
    });
    let corners: Vec<_> = corners.collect();
    let normal = mesh.face_area_normal(face);
    let largest = corners.iter().map(|across| across.length());
    if normal.length() <= STRAIGHT * largest.fold(0.0, f32::max) {
        return if corners.is_empty() { 0.0 } else { FRAC_PI_2 };
    }
    let angles = corners.into_iter().map(|across| {
        let angle = angle_between(across, normal);
        angle.min(PI - angle)
    });
    angles.fold(0.0, f32::max)
}
