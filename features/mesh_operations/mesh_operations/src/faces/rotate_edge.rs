use crate::common::{agreeing, is_hidden, membership, selected, with_selection};
use crate::patchwork::{Around, Patchwork};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Mix, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};
use std::collections::HashSet;

/// Turns the selected edges inside of the two faces that they cut: each end goes to the next
/// corner. Two edges of the same face do not turn together: only the first one does.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.rotate_edge")]
pub struct RotateEdge {
    /// Turns them the other way.
    pub backwards: bool,
}

impl Operation for RotateEdge {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let mut turner = Turner {
            mesh,
            topology: &topology,
            backwards: self.backwards,
            patchwork: Patchwork::new(mesh),
            turned: HashSet::new(),
        };
        for edge in inside(&selection, &topology) {
            turner.turn(edge);
        }
        let turned = turner.turned;
        if turned.is_empty() {
            return Err(OperationError::new("select an edge between two faces"));
        }
        let mesh = agreeing(turner.patchwork.finish());
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let new = edges.filter(|edge| turned.contains(&sorted(mesh.edges()[*edge as usize])));
        let is_new = membership(mesh.count(Domain::Edge), new);
        let selection = Selection::of_edges(&mesh, |edge| is_new[edge as usize]);
        Ok(with_selection(mesh, &selection))
    }
}

/// The edges to turn: those between two selected faces, or else every selected one.
///
/// # Arguments
///
/// * `selection` - What is selected.
/// * `topology` - The topology of the mesh.
fn inside(selection: &Selection, topology: &Topology) -> Vec<u32> {
    let between = |edge: &u32| {
        let mut faces = topology.edge_faces(*edge);
        let has_two = topology.edge_corners(*edge).len() == 2;
        has_two && faces.all(|face| selection.faces[face as usize])
    };
    let edges: Vec<_> = selection.elements(Domain::Edge).collect();
    let inner: Vec<_> = edges.iter().copied().filter(between).collect();
    if inner.is_empty() { edges } else { inner }
}

/// The ends of an edge, the lowest one first.
///
/// # Arguments
///
/// * `ends` - The ends.
fn sorted(ends: [u32; 2]) -> [u32; 2] {
    let [a, b] = ends;
    [a.min(b), a.max(b)]
}

/// Turns the edges of a mesh one by one.
struct Turner<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    backwards: bool,
    patchwork: Patchwork<'a>,
    /// The ends of the edges once they turned, the lowest one first.
    turned: HashSet<[u32; 2]>,
}

impl Turner<'_> {
    /// Turns an edge, if it can: it needs two visible faces that did not change yet, and no other
    /// edge where it goes.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn turn(&mut self, edge: u32) {
        let Some((faces, [first, second])) = self.sides(edge) else {
            return;
        };
        let parts = [self.part(&first, &second), self.part(&second, &first)];
        let new = [&first, &second].map(|around| match self.backwards {
            true => around[around.len() - 1].0,
            false => around[2].0,
        });
        if !parts.iter().all(is_simple) || self.has_edge(new) {
            return;
        }
        self.turned.insert(sorted(new));
        self.patchwork.remove_edge(self.mesh.edges()[edge as usize]);
        self.patchwork.edge(new, Mix::copy(edge));
        for (face, part) in faces.into_iter().zip(parts) {
            self.patchwork.replace(face, vec![part]);
        }
    }

    /// The two faces of an edge, with the corners of each one from the edge. `None` if they cannot
    /// change.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn sides(&self, edge: u32) -> Option<([u32; 2], [Around; 2])> {
        let [one, other] = *self.topology.edge_corners(edge) else {
            return None;
        };
        let faces = [one, other].map(|corner| self.topology.corner_face(corner));
        let is_free =
            |face: &u32| !self.patchwork.is_changed(*face) && !is_hidden(self.mesh, *face);
        let are_facing = self.mesh.corner_vertex(one) != self.mesh.corner_vertex(other);
        if !faces.iter().all(is_free) || !are_facing || faces[0] == faces[1] {
            return None;
        }
        let sides = [(one, faces[0]), (other, faces[1])].map(|(corner, face)| {
            let mut around = self.patchwork.around(face);
            around.rotate_left((corner - self.mesh.face(face).indices().start) as usize);
            around
        });
        Some((faces, sides))
    }

    /// Whether there is an edge between two vertices, in the mesh or among those that turned.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices.
    fn has_edge(&self, ends: [u32; 2]) -> bool {
        let ends = sorted(ends);
        let mut edges = self.topology.vertex_edges(ends[0]).iter();
        let is_it = |edge: &u32| sorted(self.mesh.edges()[*edge as usize]) == ends;
        self.turned.contains(&ends) || edges.any(is_it)
    }

    /// One of the faces once the edge turned.
    ///
    /// # Arguments
    ///
    /// * `around` - Its corners. The edge goes from the first one to the second one.
    /// * `other` - The corners of the other face, in the same order.
    fn part(&self, around: &Around, other: &Around) -> Around {
        match self.backwards {
            true => [&other[other.len() - 1..], &around[1..]].concat(),
            false => [&around[2..], &around[..1], &other[2..3]].concat(),
        }
    }
}

/// Whether a face has at least three corners, all different.
///
/// # Arguments
///
/// * `around` - The corners.
fn is_simple(around: &Around) -> bool {
    let vertices: HashSet<_> = around.iter().map(|(vertex, _)| *vertex).collect();
    vertices.len() == around.len() && around.len() > 2
}
