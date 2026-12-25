//! The smallest convex shape around the selection.

mod quick;

use crate::common::{agreeing_with_faces, selected, with_selection};
use crate::patchwork::Around as Corners;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::{Kept, Selection, flatten};
use modeling_types::{Operation, OperationError};
use quick::{Around, hull};
use std::collections::HashSet;

/// How much two faces of the hull can turn from each other to be in the same plane, in radians.
const FLAT: f32 = 1e-3;

/// Wraps what is selected in the smallest shape that has no hollow, like a sheet that is pulled
/// tight.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.convex_hull")]
pub struct ConvexHull {
    /// Removes what is selected and ends inside of the shape.
    pub removes_inside: bool,
    /// Makes a single face of the triangles that are in the same plane.
    pub joins_flat: bool,
}

impl Default for ConvexHull {
    fn default() -> Self {
        Self {
            removes_inside: true,
            joins_flat: true,
        }
    }
}

impl Operation for ConvexHull {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let vertices: Vec<_> = selection.elements(Domain::Vertex).collect();
        let points: Vec<_> = vertices.iter().map(|it| mesh.position(*it)).collect();
        let on_mesh = |point: u32| vertices[point as usize];
        let faces: Vec<Vec<u32>> = match hull(&points) {
            Around::Solid(sides) => sides.iter().map(|it| it.map(on_mesh).to_vec()).collect(),
            Around::Flat(line) => vec![line.into_iter().map(on_mesh).collect()],
            Around::Nothing => {
                return Err(OperationError::new(
                    "the selection has to be larger than a line",
                ));
            }
        };
        let topology = Topology::new(mesh);
        let faces: Vec<_> = faces
            .iter()
            .map(|face| as_before(mesh, &topology, &selection, face))
            .collect();
        let wrapped = self.wrapped(mesh, &selection, faces);
        if !self.joins_flat {
            return Ok(wrapped);
        }
        let new = Selection::of(&wrapped);
        let takes =
            |domain, element: u32| domain == Domain::Edge && new.list(domain)[element as usize];
        Ok(agreeing_with_faces(flatten(&wrapped, FLAT, takes)))
    }
}

/// A new face, with what it is made from.
struct Side {
    corners: Corners,
    /// The face of the mesh that has all of its vertices, if there is one.
    from: Option<u32>,
}

impl ConvexHull {
    /// The mesh with the shape around what is selected. Only the faces of the shape are selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `selection` - What is selected.
    /// * `sides` - The faces of the shape.
    fn wrapped(&self, mesh: &EditMesh, selection: &Selection, sides: Vec<Side>) -> EditMesh {
        let replaced: HashSet<_> = sides.iter().filter_map(|side| side.from).collect();
        let is_gone = |face: u32| {
            let is_inside = self.removes_inside && selection.faces[face as usize];
            is_inside || replaced.contains(&face)
        };
        let mut builder = MeshBuilder::new(mesh);
        for vertex in 0..mesh.count(Domain::Vertex) as u32 {
            builder.copy_vertex(vertex);
        }
        for (edge, ends) in (0..).zip(mesh.edges()) {
            builder.edge(*ends, Mix::copy(edge));
        }
        for face in (0..mesh.count(Domain::Face) as u32).filter(|face| !is_gone(*face)) {
            builder.copy_face(face, |vertex| vertex);
        }
        let first = builder.face_count() as u32;
        for side in sides {
            let from = side.from.map_or_else(Mix::nothing, Mix::copy);
            builder.face(side.corners, from);
        }
        let wrapped = builder.finish();
        let new = Selection::of_faces(&wrapped, |face| face >= first);
        let wrapped = with_selection(wrapped, &new);
        match self.removes_inside {
            true => without_loose(&wrapped, selection),
            false => wrapped,
        }
    }
}

/// The mesh without the edges and the vertices that were selected and have no face anymore.
///
/// # Arguments
///
/// * `mesh` - The mesh. Its first vertices and edges are those that it had before.
/// * `before` - What was selected.
fn without_loose(mesh: &EditMesh, before: &Selection) -> EditMesh {
    let mut edges = vec![true; mesh.count(Domain::Edge)];
    let mut vertices = vec![true; mesh.count(Domain::Vertex)];
    before
        .elements(Domain::Edge)
        .for_each(|edge| edges[edge as usize] = false);
    for edge in mesh
        .faces()
        .flat_map(|face| face.edges().collect::<Vec<_>>())
    {
        edges[edge as usize] = true;
    }
    before
        .elements(Domain::Vertex)
        .for_each(|vertex| vertices[vertex as usize] = false);
    for (ends, _) in mesh.edges().iter().zip(&edges).filter(|(_, keeps)| **keeps) {
        ends.iter().for_each(|end| vertices[*end as usize] = true);
    }
    let kept = Kept {
        vertices,
        edges,
        faces: vec![true; mesh.count(Domain::Face)],
    };
    kept.of(mesh)
}

/// The corners of a new face, made from those of a selected face that has all of its vertices if
/// there is one, with this face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
/// * `vertices` - The vertices around the new face.
fn as_before(
    mesh: &EditMesh,
    topology: &Topology,
    selection: &Selection,
    vertices: &[u32],
) -> Side {
    let corner_of = |face: u32, vertex: u32| {
        let face = mesh.face(face);
        let mut corners = face.vertices().zip(face.indices());
        corners.find_map(|(other, corner)| (other == vertex).then_some(corner))
    };
    let mut faces = topology.vertex_faces(vertices[0]);
    let known = faces.find_map(|face| {
        let corners = vertices.iter().map(|vertex| corner_of(face, *vertex));
        let corners = corners.collect::<Option<Vec<_>>>()?;
        selection.faces[face as usize].then_some((face, corners))
    });
    let Some((face, corners)) = known else {
        let corners = vertices.iter().map(|vertex| (*vertex, Mix::nothing()));
        return Side {
            corners: corners.collect(),
            from: None,
        };
    };
    let corners = vertices
        .iter()
        .copied()
        .zip(corners.into_iter().map(Mix::copy));
    Side {
        corners: corners.collect(),
        from: Some(face),
    }
}
