use edit_mesh_types::{Domain, EditMesh, Topology};
use mesh_tools_types::groups;
use std::collections::BTreeMap;

/// An edge, with its ends from where its line comes to where it goes.
pub type Side = (u32, [u32; 2]);

/// The edges that do not have a face on both sides, line by line. Each one goes from the end of the one before it, and
/// the way that its face turns if it has one: the faces made from them then turn the same way. All the borders of a
/// surface are together.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn outline(mesh: &EditMesh) -> Vec<Vec<Side>> {
    let topology = Topology::new(mesh);
    let corners = mesh.faces().flat_map(|face| {
        let vertices: Vec<_> = face.vertices().collect();
        let links = vertices.windows(2).map(|ends| [ends[0], ends[1]]);
        links.collect::<Vec<_>>()
    });
    let surface = groups(mesh.count(Domain::Vertex), corners);
    let mut lines: BTreeMap<u32, Vec<Side>> = BTreeMap::new();
    let mut follower = Follower::new(mesh, &topology);
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        if let [corner] = topology.edge_corners(edge) {
            let ends = [*corner, topology.next(*corner)].map(|it| mesh.corner_vertex(it));
            let line = lines.entry(surface[ends[0] as usize]).or_default();
            follower.follow((edge, ends), line);
        }
    }
    let mut lines: Vec<_> = lines.into_values().collect();
    for (edge, ends) in (0..).zip(mesh.edges()) {
        if topology.edge_corners(edge).is_empty() {
            let mut line = Vec::new();
            follower.follow((edge, *ends), &mut line);
            lines.extend((!line.is_empty()).then_some(line));
        }
    }
    lines
}

/// What goes along the lines of a mesh.
struct Follower<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    /// Whether each edge is in a line.
    is_known: Vec<bool>,
}

impl<'a> Follower<'a> {
    /// Starts without any line.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    fn new(mesh: &'a EditMesh, topology: &'a Topology) -> Self {
        Self {
            mesh,
            topology,
            is_known: vec![false; mesh.count(Domain::Edge)],
        }
    }

    /// Adds an edge to a line, with those that have no face and that come before or after it. Nothing is added if the
    /// edge is in a line already.
    ///
    /// # Arguments
    ///
    /// * `first` - The edge.
    /// * `line` - The line.
    fn follow(&mut self, first: Side, line: &mut Vec<Side>) {
        let mut waiting = vec![first];
        while let Some((edge, ends)) = waiting.pop() {
            if std::mem::replace(&mut self.is_known[edge as usize], true) {
                continue;
            }
            line.push((edge, ends));
            let [start, end] = ends;
            let after = self.beside(edge, end);
            let before = self.beside(edge, start);
            waiting.extend(after.map(|(edge, far)| (edge, [end, far])));
            waiting.extend(before.map(|(edge, far)| (edge, [far, start])));
        }
    }

    /// The edge without any face that goes on after another one, with its other end. `None` where a line stops or where
    /// several ones meet.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge before.
    /// * `vertex` - The vertex between both.
    fn beside(&self, edge: u32, vertex: u32) -> Option<(u32, u32)> {
        let is_outside = |edge: &&u32| self.topology.edge_corners(**edge).len() < 2;
        let around = self.topology.vertex_edges(vertex).iter();
        let around: Vec<_> = around.filter(is_outside).copied().collect();
        let [one, other] = around[..] else {
            return None;
        };
        let next = if one == edge { other } else { one };
        let is_wire = self.topology.edge_corners(next).is_empty();
        let [a, b] = self.mesh.edges()[next as usize];
        is_wire.then_some((next, if a == vertex { b } else { a }))
    }
}
