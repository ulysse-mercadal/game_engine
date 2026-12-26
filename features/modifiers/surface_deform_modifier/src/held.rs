//! Where each vertex of a mesh is held on a surface.

use edit_mesh_types::{EditMesh, Topology};
use glam::Vec3;
use mesh_tools_types::{MeshRays, SurfacePoint, in_parallel, surface_turns};

/// The closest place of the surface for each vertex, as both were.
#[derive(Debug)]
pub struct Held {
    mesh: Vec<Vec3>,
    surface: EditMesh,
    topology: Topology,
    /// `None` if the surface has no face.
    points: Vec<Option<SurfacePoint>>,
}

impl Held {
    /// Finds them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The vertices that follow the surface.
    /// * `surface` - The surface, in the same space.
    pub fn new(mesh: &[Vec3], surface: EditMesh) -> Self {
        let rays = MeshRays::whole(&surface);
        let nearest = |vertex: usize| rays.nearest(mesh[vertex], f32::MAX.sqrt());
        Self {
            mesh: mesh.to_vec(),
            points: in_parallel(mesh.len(), nearest),
            topology: Topology::new(&surface),
            surface,
        }
    }

    /// Whether these are the places of a mesh on a surface.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The vertices of the mesh.
    /// * `rest` - Those of the surface.
    /// * `surface` - What has its faces.
    pub fn is_for(&self, mesh: &[Vec3], rest: &[Vec3], surface: &EditMesh) -> bool {
        let is_same_place = self.mesh == mesh && self.surface.positions() == rest;
        is_same_place && self.surface.has_same_faces(surface)
    }

    /// How far each vertex goes with the surface: it stays at the same distance, and turns around like
    /// the surface did.
    ///
    /// # Arguments
    ///
    /// * `now` - The surface now.
    pub fn follow(&self, now: &EditMesh) -> Vec<Vec3> {
        let turns = surface_turns(&self.surface, now, &self.topology);
        let vertices = self.mesh.iter().zip(&self.points);
        let ends = vertices.map(|(place, point)| {
            let Some(point) = point else {
                return Vec3::ZERO;
            };
            let offset = *place - point.place;
            let corners = point.vertices.iter().zip(point.shares);
            let turned = corners.map(|(vertex, share)| turns[*vertex as usize] * offset * share);
            point.mix(now.positions()) + turned.sum::<Vec3>() - *place
        });
        ends.collect()
    }
}
