//! The smallest convex shape around the selection.

use crate::common::{agreeing_with_faces, selected, with_selection};
use crate::fill::turned_like_neighbors;
use crate::patchwork;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Around, CrossedLines, Kept, Selection, flatten, hull};
use modeling_types::{Operation, OperationError};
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
        let topology = Topology::new(mesh);
        let faces: Vec<Vec<u32>> = match hull(&points) {
            Around::Solid(sides) => sides.iter().map(|it| it.map(on_mesh).to_vec()).collect(),
            Around::Flat(line) => {
                let line = line.into_iter().map(on_mesh).collect();
                vec![turned_as_before(mesh, &topology, &selection, line)]
            }
            Around::Nothing => {
                return Err(OperationError::new(
                    "the selection has to be larger than a line",
                ));
            }
        };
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
        Ok(agreeing_with_faces(flatten(
            &wrapped,
            FLAT,
            CrossedLines::default(),
            takes,
        )))
    }
}

/// Turns a flat shape where the faces that it replaces look, or like the faces around it if there is none. Returns its
/// vertices in the right order.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
/// * `line` - The vertices around the shape.
fn turned_as_before(
    mesh: &EditMesh,
    topology: &Topology,
    selection: &Selection,
    mut line: Vec<u32>,
) -> Vec<u32> {
    let faces = selection.elements(Domain::Face);
    let looks: Vec3 = faces.map(|face| mesh.face_area_normal(face)).sum();
    if looks == Vec3::ZERO {
        return turned_like_neighbors(mesh, topology, line);
    }
    let normal = newell_normal(line.iter().map(|vertex| mesh.position(*vertex)));
    if normal.dot(looks) < 0.0 {
        line.reverse();
    }
    line
}

/// A new face, with what it is made from.
struct Side {
    corners: patchwork::Around,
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
    let others = |list: &[bool], count| {
        let others = list.iter().map(|it| !it).chain(std::iter::repeat(true));
        others.take(count).collect()
    };
    let kept = Kept {
        vertices: others(&before.vertices, mesh.count(Domain::Vertex)),
        edges: others(&before.edges, mesh.count(Domain::Edge)),
        faces: vec![true; mesh.count(Domain::Face)],
    };
    kept.with_needs(mesh).of(mesh)
}

/// The corners of a new face, made from those of a face that has all of its vertices if there is
/// one, with this face. The new one takes its place, so all its vertices have to be selected.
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
        let is_selected = |vertex: u32| selection.vertices[vertex as usize];
        let is_inside = mesh.face(face).vertices().all(is_selected);
        is_inside.then_some((face, corners))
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
