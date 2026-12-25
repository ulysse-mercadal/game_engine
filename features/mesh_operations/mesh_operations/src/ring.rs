//! Cuts the faces between lines of edges, and makes the result round.

use crate::common::{membership, selected, with_selection};
use crate::cut::{MAX_CUTS, cut_edges};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, next_in_loop};
use modeling_types::{Operation, OperationError};

/// Cuts the selected edges, which go from one line to another as the bars of a ladder, and rounds
/// the surface between these lines to follow what is behind them.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.subdivide_ring")]
pub struct SubdivideRing {
    /// How many times each edge is cut.
    pub cuts: u32,
    /// How much the surface follows what is behind the lines: 0 keeps the edges straight.
    pub roundness: f32,
}

impl Default for SubdivideRing {
    fn default() -> Self {
        Self {
            cuts: 10,
            roundness: 1.0,
        }
    }
}

impl Operation for SubdivideRing {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let bars = bars(mesh, &topology, &selection);
        if !bars.contains(&true) {
            return Err(OperationError::new("select the edges between two lines"));
        }
        let cuts = self.cuts.clamp(1, MAX_CUTS);
        let part = |_, cut: u32| (cut + 1) as f32 / (cuts + 1) as f32;
        let mut cut = cut_edges(mesh, &bars, cuts, part)?;
        let mut vertex = mesh.count(Domain::Vertex);
        let positions = cut.mesh.positions_mut();
        for edge in (0..bars.len() as u32).filter(|edge| bars[*edge as usize]) {
            let slopes = slopes(mesh, &topology, edge);
            for index in 0..cuts {
                let bend = bend(slopes, part(edge, index));
                positions[vertex] += bend * self.roundness.clamp(0.0, 1.0);
                vertex += 1;
            }
        }
        let lines = membership(cut.mesh.count(Domain::Edge), cut.lines);
        let selection = Selection::of_edges(&cut.mesh, |edge| lines[edge as usize]);
        Ok(with_selection(cut.mesh, &selection))
    }
}

/// The selected edges that have another one on the other side of a face with four sides. If
/// whole faces are selected, only one direction of their edges is taken: the one of the first edge.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
fn bars(mesh: &EditMesh, topology: &Topology, selection: &Selection) -> Vec<bool> {
    let mut found = vec![false; selection.edges.len()];
    let mut is_refused = vec![false; selection.edges.len()];
    for start in selection.elements(Domain::Edge) {
        let mut waiting = Vec::new();
        if !found[start as usize] && !is_refused[start as usize] {
            waiting.push(start);
        }
        while let Some(edge) = waiting.pop() {
            let mut across = opposites(mesh, topology, edge);
            across.retain(|[other, ..]| selection.edges[*other as usize]);
            for [other, sides @ ..] in across {
                is_refused[sides[0] as usize] = true;
                is_refused[sides[1] as usize] = true;
                found[edge as usize] = true;
                waiting.extend((!found[other as usize]).then_some(other));
                found[other as usize] = true;
            }
        }
    }
    found
}

/// The edge on the other side of each face with four sides around an edge, then the two edges that
/// link it to this one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge.
fn opposites(mesh: &EditMesh, topology: &Topology, edge: u32) -> Vec<[u32; 3]> {
    let has_four_sides = |corner: &&u32| mesh.face(topology.corner_face(**corner)).len() == 4;
    let corners = topology.edge_corners(edge).iter().filter(has_four_sides);
    let across = corners.map(|corner| {
        let next = topology.next(*corner);
        [topology.next(next), next, topology.previous(*corner)].map(|it| mesh.corner_edge(it))
    });
    across.collect()
}

/// The direction of the surface at both ends of an edge, as if the edge went on: how far it goes
/// for the whole length of the edge. The one of the edge itself where nothing goes on.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `edge` - The edge.
fn slopes(mesh: &EditMesh, topology: &Topology, edge: u32) -> [Vec3; 3] {
    let [a, b] = mesh.edges()[edge as usize];
    let along = mesh.position(b) - mesh.position(a);
    let after = |vertex: u32| {
        let next = next_in_loop(topology, edge, vertex)?;
        let [c, d] = mesh.edges()[next as usize];
        let other = if c == vertex { d } else { c };
        let direction = (mesh.position(vertex) - mesh.position(other)).normalize_or_zero();
        Some(direction * along.length())
    };
    [
        after(a).unwrap_or(along),
        along,
        after(b).map_or(along, |it| -it),
    ]
}

/// How far a point of a round line is from the straight one.
///
/// # Arguments
///
/// * `slopes` - The directions of the round line at its start, of the straight one, and of the
///   round one at its end.
/// * `part` - Where the point is, from 0 to 1.
fn bend(slopes: [Vec3; 3], part: f32) -> Vec3 {
    let [start, along, end] = slopes;
    let rest = 1.0 - part;
    (start - along) * part * rest * rest - (end - along) * part * part * rest
}
