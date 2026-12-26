use crate::{badness, precision};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{MeshRays, RayHit, in_parallel};
use modeling_types::{Findings, MeshCheck, OperationError};

/// Finds the faces with little matter behind them.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[component(id = "check.thin_walls")]
pub struct ThinWalls {
    /// The thickness that is enough, in meters.
    pub thickness: f32,
}

impl Default for ThinWalls {
    fn default() -> Self {
        Self { thickness: 0.01 }
    }
}

impl MeshCheck for ThinWalls {
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError> {
        let rays = MeshRays::whole(mesh);
        let closest = precision(mesh);
        let values = in_parallel(mesh.count(Domain::Face), |face| {
            let thickness = self.thickness_at(mesh, &rays, closest, face as u32);
            thickness.map_or(0.0, |thickness| badness(-thickness, -self.thickness, 0.0))
        });
        Ok(Findings {
            domain: Domain::Face,
            values,
        })
    }
}

impl ThinWalls {
    /// The smallest thickness behind the triangles of a face, from the middle of each. `None` if it is enough.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `rays` - Finds its faces.
    /// * `closest` - What is closer only touches the face.
    /// * `face` - The face.
    fn thickness_at(
        &self,
        mesh: &EditMesh,
        rays: &MeshRays,
        closest: f32,
        face: u32,
    ) -> Option<f32> {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        let normal = mesh.face_normal(face);
        let triangles = mesh.face_triangles(face).into_iter();
        let middles = triangles.map(|corners| {
            let corners = corners.map(|corner| mesh.position(vertices[corner]));
            corners.iter().sum::<Vec3>() / 3.0
        });
        let found = middles.flat_map(|middle| {
            let hits = rays.all_hits(middle, -normal, closest..self.thickness);
            let is_way_out = |hit: &RayHit| mesh.face_normal(hit.face).dot(normal) < 0.0;
            hits.into_iter().filter(is_way_out).map(|hit| hit.distance)
        });
        found.min_by(f32::total_cmp)
    }
}
