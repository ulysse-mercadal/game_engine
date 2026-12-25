//! Closes the holes of a surface.

use crate::common::{agreeing, selected};
use crate::fill::{is_face, turned_like_neighbors};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::simple_loops;
use modeling_types::{Operation, OperationError};
use std::collections::HashMap;

/// Adds a face in the holes whose edges are all selected. It continues the ones next to it: the
/// same side, the same material. The border of an open surface is a hole too, unless a face
/// already has the same vertices.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.fill_holes")]
pub struct FillHoles {
    /// Leaves the holes that have more sides open. 0 closes all of them.
    pub sides: u32,
}

impl Default for FillHoles {
    fn default() -> Self {
        Self { sides: 4 }
    }
}

impl Operation for FillHoles {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|position| position);
        let before = builder.face_count();
        let mut is_seen = vec![false; mesh.count(Domain::Edge)];
        for edge in selection.elements(Domain::Edge) {
            if is_seen[edge as usize] || topology.edge_corners(edge).len() != 1 {
                continue;
            }
            for hole in simple_loops(border(mesh, &topology, edge, &mut is_seen)) {
                let is_small = self.sides == 0 || hole.len() <= self.sides as usize;
                if is_small && hole.iter().all(|(_, edge)| selection.edges[*edge as usize]) {
                    fill(&mut builder, &topology, &hole);
                }
            }
        }
        match builder.face_count() == before {
            true => Err(OperationError::new("no hole is small enough")),
            false => Ok(agreeing(builder.finish())),
        }
    }
}

/// Adds a face in a hole, unless there is one with the same vertices.
///
/// # Arguments
///
/// * `builder` - Where to add it. It has all the vertices of its source.
/// * `topology` - The topology of the source.
/// * `hole` - The vertices around it, each with an edge that it has there.
fn fill(builder: &mut MeshBuilder, topology: &Topology, hole: &[(u32, u32)]) {
    let mesh = builder.source();
    let vertices: Vec<_> = hole.iter().map(|(vertex, _)| *vertex).collect();
    if is_face(mesh, topology, &vertices) {
        return;
    }
    let corner = |vertex: u32, edge: u32| {
        let corner = topology.edge_corners(edge)[0];
        match mesh.corner_vertex(corner) == vertex {
            true => corner,
            false => topology.next(corner),
        }
    };
    let corners: HashMap<_, _> = hole
        .iter()
        .map(|(vertex, edge)| (*vertex, corner(*vertex, *edge)))
        .collect();
    let beside = corners.values().map(|corner| topology.corner_face(*corner));
    let from = beside.min().map_or(Mix::nothing(), Mix::copy);
    let around = turned_like_neighbors(mesh, topology, vertices).into_iter();
    let around = around.map(|vertex| (vertex, Mix::copy(corners[&vertex])));
    builder.face(around.collect::<Vec<_>>(), from);
}

/// The vertices around a hole, each with the edge that goes to the next one. It comes back to a
/// vertex where several holes touch. Empty if the line does not close.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `start` - An edge that has only one face.
/// * `is_seen` - Whether each edge was around a hole already. Those of this one become so.
fn border(
    mesh: &EditMesh,
    topology: &Topology,
    start: u32,
    is_seen: &mut [bool],
) -> Vec<(u32, u32)> {
    let [mut vertex, _] = mesh.edges()[start as usize];
    let mut edge = start;
    let mut around = Vec::new();
    loop {
        is_seen[edge as usize] = true;
        around.push((vertex, edge));
        let [a, b] = mesh.edges()[edge as usize];
        vertex = if a == vertex { b } else { a };
        match next_around_hole(mesh, topology, edge, vertex) {
            Some(next) if next == start => return around,
            Some(next) if !is_seen[next as usize] => edge = next,
            _ => return Vec::new(),
        }
    }
}

/// The next edge around a hole. `None` if the surface has no such edge.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - An edge that has only one face.
/// * `vertex` - The end of `edge` to turn around.
pub(crate) fn next_around_hole(
    mesh: &EditMesh,
    topology: &Topology,
    edge: u32,
    vertex: u32,
) -> Option<u32> {
    let mut corner = *topology.edge_corners(edge).first()?;
    for _ in 0..topology.vertex_corners(vertex).len() {
        let is_after = mesh.corner_vertex(corner) != vertex;
        let side = match is_after {
            true => topology.next(corner),
            false => topology.previous(corner),
        };
        let edge = mesh.corner_edge(side);
        corner = match topology.edge_corners(edge) {
            [_] => return Some(edge),
            [a, b] => *if *a == side { b } else { a },
            _ => return None,
        };
    }
    None
}
