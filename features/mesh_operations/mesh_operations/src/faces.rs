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

use crate::common::{groups, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology, newell_normal};
use engine_api::ecs::Component;
use mesh_tools_types::{Selection, triangulate_faces};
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

/// The mesh with some faces turned over.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - Whether to turn each face.
fn turned(mesh: &EditMesh, faces: &[bool]) -> EditMesh {
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        builder.copy_vertex(vertex);
    }
    for (edge, ends) in (0..).zip(mesh.edges()) {
        builder.edge(*ends, Mix::copy(edge));
    }
    for (index, face) in (0..).zip(mesh.faces()) {
        if faces[index as usize] {
            let corners = face.vertices().zip(face.indices()).rev();
            let corners = corners.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
            builder.face(corners, Mix::copy(index));
        } else {
            builder.copy_face(index, |vertex| vertex);
        }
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
        let topology = Topology::new(mesh);
        let mut turns = vec![None; mesh.count(Domain::Face)];
        for first in selection.elements(Domain::Face) {
            if turns[first as usize].is_some() {
                continue;
            }
            let part = turned_like(first, mesh, &topology, &selection, &mut turns);
            let is_turned = |face: &u32| turns[*face as usize] == Some(true);
            if (outward(mesh, &part, is_turned) < 0.0) != self.inside {
                for face in part {
                    turns[face as usize] = turns[face as usize].map(|turn| !turn);
                }
            }
        }
        let turns: Vec<_> = turns.into_iter().map(|turn| turn == Some(true)).collect();
        Ok(turned(mesh, &turns))
    }
}

/// Finds which of the selected faces that are linked to one must turn to look the same
/// way as it, and returns all these faces, the first one included. Faces are linked by
/// edges that have exactly two sides.
///
/// # Arguments
///
/// * `first` - The face that the others follow. It is noted as not turning, but the caller can still turn the whole group.
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
/// * `turns` - Whether each face turns, or `None` if it is not known yet. It is filled for the faces that are returned, and those already known are left out.
fn turned_like(
    first: u32,
    mesh: &EditMesh,
    topology: &Topology,
    selection: &Selection,
    turns: &mut [Option<bool>],
) -> Vec<u32> {
    let mut part = vec![first];
    turns[first as usize] = Some(false);
    let mut index = 0;
    while let Some(face) = part.get(index).copied() {
        index += 1;
        for corner in mesh.face(face).indices() {
            let [a, b] = topology.edge_corners(mesh.corner_edge(corner)) else {
                continue;
            };
            let other = if *a == corner { *b } else { *a };
            let neighbor = topology.corner_face(other);
            if !selection.faces[neighbor as usize] || turns[neighbor as usize].is_some() {
                continue;
            }
            let agrees = mesh.corner_vertex(corner) != mesh.corner_vertex(other);
            turns[neighbor as usize] = turns[face as usize].map(|turn| turn == agrees);
            part.push(neighbor);
        }
    }
    part
}

/// Above zero if faces look away from the middle of their shape, on the whole.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - The faces of the shape.
/// * `is_turned` - Tells whether each face counts as turned over.
fn outward(mesh: &EditMesh, faces: &[u32], is_turned: impl Fn(&u32) -> bool) -> f32 {
    let centers = faces.iter().map(|face| mesh.face_center(*face));
    let middle = centers.sum::<glam::Vec3>() / faces.len() as f32;
    let parts = faces.iter().map(|face| {
        let points: Vec<_> = mesh
            .face(*face)
            .vertices()
            .map(|it| mesh.position(it))
            .collect();
        let normal = newell_normal(points.iter().copied());
        let part = normal.dot(mesh.face_center(*face) - middle);
        if is_turned(face) { -part } else { part }
    });
    parts.sum()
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

/// For each vertex, the part of the mesh that it belongs to.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn parts(mesh: &EditMesh) -> Vec<u32> {
    groups(mesh.count(Domain::Vertex), mesh.edges().iter().copied())
}
