use crate::common::{agreeing, membership, selected, with_selection};
use crate::patchwork::{Around, Patchwork};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};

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
        let mut patchwork = Patchwork::new(mesh);
        let mut turned = Vec::new();
        for edge in inside(&selection, &topology) {
            turned.extend(self.turn(mesh, &topology, &mut patchwork, edge));
        }
        if turned.is_empty() {
            return Err(OperationError::new("select an edge between two faces"));
        }
        let mesh = agreeing(patchwork.finish());
        let ends = |edge: u32| {
            let [a, b] = mesh.edges()[edge as usize];
            [a.min(b), a.max(b)]
        };
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let new = edges.filter(|edge| turned.contains(&ends(*edge)));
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
        faces.all(|face| selection.faces[face as usize])
    };
    let edges: Vec<_> = selection.elements(Domain::Edge).collect();
    let inner: Vec<_> = edges.iter().copied().filter(between).collect();
    if inner.is_empty() { edges } else { inner }
}

impl RotateEdge {
    /// Turns an edge. Returns its new ends, the lowest one first, or `None` if it cannot turn: it
    /// has not two faces, one of them changed already, or the new edge is there already.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `patchwork` - Where to change its faces.
    /// * `edge` - The edge.
    fn turn(
        &self,
        mesh: &EditMesh,
        topology: &Topology,
        patchwork: &mut Patchwork,
        edge: u32,
    ) -> Option<[u32; 2]> {
        let [one, other] = *topology.edge_corners(edge) else {
            return None;
        };
        let faces = [one, other].map(|corner| topology.corner_face(corner));
        let is_free = faces.iter().all(|face| !patchwork.is_changed(*face));
        if !is_free || faces[0] == faces[1] || mesh.corner_vertex(one) == mesh.corner_vertex(other)
        {
            return None;
        }
        let sides = [(one, faces[0]), (other, faces[1])].map(|(corner, face)| {
            let mut around = patchwork.around(face);
            around.rotate_left((corner - mesh.face(face).indices().start) as usize);
            around
        });
        let new = sides.each_ref().map(|around| match self.backwards {
            true => around[around.len() - 1].0,
            false => around[2].0,
        });
        let ends = [new[0].min(new[1]), new[0].max(new[1])];
        let has_edge = |edge: &u32| {
            let [a, b] = mesh.edges()[*edge as usize];
            [a.min(b), a.max(b)] == ends
        };
        if topology.vertex_edges(ends[0]).iter().any(has_edge) {
            return None;
        }
        let [first, second] = &sides;
        let parts = [self.turned(first, second), self.turned(second, first)];
        patchwork.remove_edge(mesh.edges()[edge as usize]);
        for (face, part) in faces.into_iter().zip(parts) {
            patchwork.replace(face, vec![part]);
        }
        Some(ends)
    }

    /// One of the faces once the edge turned.
    ///
    /// # Arguments
    ///
    /// * `around` - Its corners. The edge goes from the first one to the second one.
    /// * `other` - The corners of the other face, in the same order.
    fn turned(&self, around: &Around, other: &Around) -> Around {
        match self.backwards {
            true => [&other[other.len() - 1..], &around[1..]].concat(),
            false => [&around[2..], &around[..1], &other[2..3]].concat(),
        }
    }
}
