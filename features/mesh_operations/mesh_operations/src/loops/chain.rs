use edit_mesh_types::{EditMesh, Topology};
use mesh_tools_types::next_in_loop;

/// Vertices that edges link one after the other.
#[derive(Clone, Debug)]
pub struct Chain {
    /// In order. The first one is only there once.
    pub vertices: Vec<u32>,
    /// Whether an edge goes from the last vertex to the first one.
    pub is_closed: bool,
}

/// Puts edges in lines. Where more than two of them meet, a line goes straight on or stops.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `takes` - Tells whether to take each edge.
pub fn chains(mesh: &EditMesh, topology: &Topology, takes: impl Fn(u32) -> bool) -> Vec<Chain> {
    let edges = 0..mesh.edges().len() as u32;
    let is_taken: Vec<_> = edges.clone().map(takes).collect();
    let mut walker = Walker {
        mesh,
        topology,
        waits: is_taken.clone(),
        is_taken,
    };
    edges.filter_map(|edge| walker.chain(edge)).collect()
}

struct Walker<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    is_taken: Vec<bool>,
    /// Whether each edge is not in a line yet.
    waits: Vec<bool>,
}

impl Walker<'_> {
    /// The line that has an edge. `None` if the edge is not taken, or already in a line.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn chain(&mut self, edge: u32) -> Option<Chain> {
        if !std::mem::take(&mut self.waits[edge as usize]) {
            return None;
        }
        let [first, second] = self.mesh.edges()[edge as usize];
        let mut vertices = self.follow(edge, first);
        let is_closed = vertices.last() == Some(&second);
        vertices.reverse();
        vertices.push(first);
        if !is_closed {
            vertices.push(second);
            vertices.extend(self.follow(edge, second));
        }
        Some(Chain {
            vertices,
            is_closed,
        })
    }

    /// The vertices that come after an edge, until the line stops or is back at the edge.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `vertex` - The end of `edge` to go on from.
    fn follow(&mut self, mut edge: u32, mut vertex: u32) -> Vec<u32> {
        let mut line = Vec::new();
        while let Some(next) = self.next(edge, vertex) {
            if !std::mem::take(&mut self.waits[next as usize]) {
                break;
            }
            let [a, b] = self.mesh.edges()[next as usize];
            vertex = if a == vertex { b } else { a };
            line.push(vertex);
            edge = next;
        }
        line
    }

    /// The edge that goes on after another one. `None` if the line stops there.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `vertex` - The end of `edge` to go on from.
    fn next(&self, edge: u32, vertex: u32) -> Option<u32> {
        let around = self.topology.vertex_edges(vertex).iter().copied();
        let mut others = around.filter(|it| *it != edge && self.is_taken[*it as usize]);
        let next = others.next()?;
        match others.next() {
            None => Some(next),
            Some(_) => {
                let next = next_in_loop(self.topology, edge, vertex);
                next.filter(|next| self.is_taken[*next as usize])
            }
        }
    }
}
