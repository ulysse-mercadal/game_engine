//! Closes the holes of a surface.

use crate::common::{agreeing, selected};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};

/// Adds a face in the holes whose edges are all selected. It continues the one next to it: the
/// same side, the same material.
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
            let hole = hole(mesh, &topology, edge, &mut is_seen);
            let is_small = self.sides == 0 || hole.len() <= self.sides as usize;
            if is_small
                && !hole.is_empty()
                && hole.iter().all(|edge| selection.edges[*edge as usize])
            {
                fill(&mut builder, &topology, &hole);
            }
        }
        match builder.face_count() == before {
            true => Err(OperationError::new("no hole is small enough")),
            false => Ok(agreeing(builder.finish())),
        }
    }
}

/// Adds a face in a hole.
///
/// # Arguments
///
/// * `builder` - Where to add it. It has all the vertices of its source.
/// * `topology` - The topology of the source.
/// * `hole` - The edges around it, in the order of [`hole`].
fn fill(builder: &mut MeshBuilder, topology: &Topology, hole: &[u32]) {
    let mesh = builder.source();
    let corners = hole.iter().map(|edge| topology.edge_corners(*edge)[0]);
    let around = corners.clone().map(|corner| {
        let end = topology.next(corner);
        (mesh.corner_vertex(end), Mix::copy(end))
    });
    let beside = corners.clone().map(|corner| topology.corner_face(corner));
    let from = beside.min().map_or(Mix::nothing(), Mix::copy);
    builder.face(around.collect::<Vec<_>>(), from);
}

/// The edges around a hole, in the order of a face that would close it. Empty if they do not
/// come back to the first one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `start` - An edge that has only one face.
/// * `is_seen` - Whether each edge was around a hole already. Those of this one become so.
fn hole(mesh: &EditMesh, topology: &Topology, start: u32, is_seen: &mut [bool]) -> Vec<u32> {
    let mut edges = vec![start];
    loop {
        let last = edges[edges.len() - 1];
        is_seen[last as usize] = true;
        let vertex = mesh.corner_vertex(topology.edge_corners(last)[0]);
        match next_around_hole(mesh, topology, last, vertex) {
            Some(next) if next == start => return edges,
            Some(next) if !is_seen[next as usize] => edges.push(next),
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
