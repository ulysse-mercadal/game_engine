//! Changes to the way that faces are turned or cut.

mod beautify;
mod connect;
mod diagonal;
mod grid_fill;
mod poke;
mod quads;
mod rotate_edge;
mod split_by_edges;
mod thicken;
mod unsubdivide;
mod uvs;

pub use beautify::Beautify;
pub use connect::ConnectPairs;
pub use diagonal::ChangeDiagonal;
pub use grid_fill::GridFill;
pub use poke::Poke;
pub use quads::TrianglesToQuads;
pub use rotate_edge::RotateEdge;
pub use split_by_edges::SplitByEdges;
pub use thicken::{SolidifyFaces, WireframeFaces};
pub use unsubdivide::Unsubdivide;
pub use uvs::{ReverseUvs, RotateUvs};

use crate::common::selected_faces;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use engine_api::ecs::Component;
use mesh_tools_types::{faces_to_turn, triangulate_faces};
use modeling_types::{Operation, OperationError};

/// Turns the selected faces to look the other way.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.flip")]
pub struct Flip;

impl Operation for Flip {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        Ok(turned(mesh, &selection.faces))
    }
}

/// The mesh with some faces that have their corners in the opposite order.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - Whether to turn each face.
pub(crate) fn turned(mesh: &EditMesh, faces: &[bool]) -> EditMesh {
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        builder.copy_vertex(vertex);
    }
    for (edge, ends) in (0..).zip(mesh.edges()) {
        builder.edge(*ends, Mix::copy(edge));
    }
    for (index, is_turned) in (0..).zip(faces) {
        if !is_turned {
            builder.copy_face(index, |vertex| vertex);
            continue;
        }
        let face = mesh.face(index);
        let corners = face.vertices().zip(face.indices()).rev();
        let corners = corners.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
        builder.face(corners, Mix::copy(index));
    }
    builder.finish()
}

/// Turns the selected faces the same way as their neighbors, outside of the shape.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.make_consistent")]
pub struct MakeConsistent {
    /// Turns them to the inside of the shape instead.
    pub inside: bool,
}

impl Operation for MakeConsistent {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let turns = faces_to_turn(mesh, |face| selection.faces[face as usize]);
        let turns = (0..).zip(turns).map(|(face, turns)| {
            let is_selected = selection.faces[face as usize];
            is_selected && (turns != self.inside)
        });
        let turns: Vec<_> = turns.collect();
        Ok(turned(mesh, &turns))
    }
}

/// Cuts the selected faces in triangles.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.triangulate")]
pub struct Triangulate;

impl Operation for Triangulate {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        Ok(triangulate_faces(mesh, |face| {
            selection.faces[face as usize]
        }))
    }
}
