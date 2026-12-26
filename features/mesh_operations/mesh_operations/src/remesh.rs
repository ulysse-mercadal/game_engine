//! What makes the whole mesh again, with faces of another size.

use crate::common::agreeing_with_faces;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use mesh_tools_types::{CrossedLines, MeshRays, flatten, hide_faces, in_parallel};
use mesh_voxels_types::{Shape, Voxels, remeshed};
use modeling_types::{Operation, OperationError};

/// Makes the surface of the whole mesh again from small cubes of the same size, whatever is selected. The mesh needs a
/// volume: its holes are closed as well as they can be, and what is inside of it is gone. The mask, the groups, the
/// materials and the colors of the vertices follow. The texture coordinates, the marks of
/// the edges and the directions that were chosen for the light are lost.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.remesh_voxels")]
pub struct RemeshVoxels {
    /// The size of a cube, in the space of the mesh. The new faces are about as large.
    pub size: f32,
    /// Makes a single face of those that are in the same plane, up to this angle in radians. All the faces are as small
    /// without it.
    pub flattens: Option<f32>,
    /// Puts the new vertices back on the old surface. Without it, the shape is softer and a little smaller.
    pub keeps_volume: bool,
}

impl Default for RemeshVoxels {
    fn default() -> Self {
        Self {
            size: 0.05,
            flattens: None,
            keeps_volume: true,
        }
    }
}

impl Operation for RemeshVoxels {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if mesh.count(Domain::Face) == 0 {
            return Err(OperationError::new("the mesh has no face"));
        }
        let voxels = Voxels {
            shape: Shape::Smooth,
            size: self.size,
            sharpness: 0.0,
        };
        let made = remeshed(mesh, &voxels);
        let mut made = made.map_err(|error| OperationError::new(error.to_string()))?;
        if self.keeps_volume {
            put_on(&mut made, mesh, self.size);
        }
        if let Some(angle) = self.flattens {
            made = with_large_faces(&made, angle.max(0.0));
        }
        let hidden = made.values::<bool>(Domain::Face, names::HIDDEN);
        if let Some(hidden) = hidden.map(<[bool]>::to_vec) {
            let topology = Topology::new(&made);
            hide_faces(&mut made, &topology, &hidden);
        }
        Ok(agreeing_with_faces(made))
    }
}

/// Moves the vertices of a mesh to the closest place of another surface.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `surface` - The one that has the surface.
/// * `longest` - How far a vertex can go. The others stay where they are.
fn put_on(mesh: &mut EditMesh, surface: &EditMesh, longest: f32) {
    let rays = MeshRays::whole(surface);
    let places = in_parallel(mesh.count(Domain::Vertex), |vertex| {
        let place = mesh.position(vertex as u32);
        let nearest = rays.nearest(place, longest);
        nearest.map_or(place, |nearest| nearest.place)
    });
    mesh.positions_mut().copy_from_slice(&places);
}

/// The same mesh with larger faces where it is flat. What the user sculpts with stays: the borders of the groups and of what
/// is hidden, and the faces where the mask changes.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `angle` - The largest one between two faces that become one, in radians.
fn with_large_faces(mesh: &EditMesh, angle: f32) -> EditMesh {
    let topology = Topology::new(mesh);
    let mask = mesh.values::<f32>(Domain::Vertex, names::MASK);
    let look = |face: u32| {
        let group: i32 = mesh.value(Domain::Face, names::GROUP, face);
        let is_hidden: bool = mesh.value(Domain::Face, names::HIDDEN, face);
        (group, is_hidden)
    };
    let has_one_mask = |edge: u32| {
        let Some(mask) = mask else {
            return true;
        };
        let first = mask[mesh.edges()[edge as usize][0] as usize];
        let faces = topology.edge_faces(edge);
        let mut vertices = faces.flat_map(|face| mesh.face(face).vertices());
        vertices.all(|vertex| mask[vertex as usize] == first)
    };
    flatten(mesh, angle, CrossedLines::default(), |domain, index| {
        let mut looks = topology.edge_faces(index).map(look);
        let first = looks.next();
        domain != Domain::Edge || looks.all(|look| Some(look) == first) && has_one_mask(index)
    })
}
