use super::chain::Chain;
use edit_mesh_types::{EditMesh, Topology};

/// The lines around the selected faces. Those that only touch at a vertex have a line each.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `faces` - Whether each face is selected.
pub fn borders(mesh: &EditMesh, topology: &Topology, faces: &[bool]) -> Vec<Chain> {
    let edges = 0..mesh.edges().len() as u32;
    let mut patch = Patch {
        mesh,
        topology,
        faces,
        waits: vec![false; edges.len()],
    };
    for edge in edges.clone() {
        patch.waits[edge as usize] = patch.is_border(edge);
    }
    edges.filter_map(|edge| patch.border(edge)).collect()
}

struct Patch<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    faces: &'a [bool],
    /// Whether each edge is on a border that is not in a line yet.
    waits: Vec<bool>,
}

impl Patch<'_> {
    /// The selected faces of an edge.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn inside(&self, edge: u32) -> impl Iterator<Item = u32> + '_ {
        let faces = self.topology.edge_faces(edge);
        faces.filter(|face| self.faces[*face as usize])
    }

    /// Whether an edge has a single selected face.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn is_border(&self, edge: u32) -> bool {
        self.inside(edge).count() == 1
    }

    /// The line that has an edge. `None` if the edge is not on a border, or already in a line.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn border(&mut self, edge: u32) -> Option<Chain> {
        if !self.waits[edge as usize] {
            return None;
        }
        let [start, mut vertex] = self.mesh.edges()[edge as usize];
        let mut vertices = vec![start];
        let mut edge = edge;
        while std::mem::take(&mut self.waits[edge as usize]) {
            vertices.push(vertex);
            let Some(next) = self.next(edge, vertex) else {
                break;
            };
            edge = next;
            let [a, b] = self.mesh.edges()[edge as usize];
            vertex = if a == vertex { b } else { a };
        }
        Some(Chain::new(vertices))
    }

    /// The edge that goes on around the same faces. `None` if they are not one next to the other.
    ///
    /// # Arguments
    ///
    /// * `edge` - An edge of the border.
    /// * `vertex` - The end of `edge` to go on from.
    fn next(&self, mut edge: u32, vertex: u32) -> Option<u32> {
        let mut face = self.inside(edge).next()?;
        for _ in self.topology.vertex_corners(vertex) {
            let is_next = |other: &u32| {
                *other != edge && self.mesh.edges()[*other as usize].contains(&vertex)
            };
            edge = self.mesh.face(face).edges().find(is_next)?;
            match self.inside(edge).find(|other| *other != face) {
                Some(other) => face = other,
                None => return Some(edge),
            }
        }
        None
    }
}
