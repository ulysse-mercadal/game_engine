use crate::{Domain, EditMesh};

/// Who touches who in a mesh. It is computed at once, and is only right until the mesh changes.
#[derive(Clone, Debug)]
pub struct Topology {
    vertex_edges: Lists,
    vertex_corners: Lists,
    edge_corners: Lists,
    corner_faces: Vec<u32>,
    corner_next: Vec<u32>,
    corner_previous: Vec<u32>,
}

/// Lists of any length, one after the other.
#[derive(Clone, Debug)]
struct Lists {
    ends: Vec<u32>,
    items: Vec<u32>,
}

impl Lists {
    /// `links` has the list where each item goes.
    fn new(count: usize, links: impl Iterator<Item = (u32, u32)> + Clone) -> Self {
        let mut starts = vec![0; count + 1];
        for (list, _) in links.clone() {
            starts[list as usize + 1] += 1;
        }
        for list in 0..count {
            starts[list + 1] += starts[list];
        }
        let mut items = vec![0; starts[count] as usize];
        // Each start moves to the end of its list while it is filled.
        for (list, item) in links {
            let place = &mut starts[list as usize];
            items[*place as usize] = item;
            *place += 1;
        }
        starts.pop();
        Self {
            ends: starts,
            items,
        }
    }

    fn get(&self, list: u32) -> &[u32] {
        let list = list as usize;
        let start = list.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.items[start as usize..self.ends[list] as usize]
    }
}

impl Topology {
    pub fn new(mesh: &EditMesh) -> Self {
        let corners = mesh.corners.iter().zip(0..);
        let edges = mesh.edges.iter().zip(0..);
        let mut corner_faces = Vec::with_capacity(mesh.corners.len());
        let mut corner_next = Vec::with_capacity(mesh.corners.len());
        let mut corner_previous = Vec::with_capacity(mesh.corners.len());
        for (face, corners) in mesh.faces().enumerate() {
            let indices = corners.indices();
            for corner in indices.clone() {
                corner_faces.push(face as u32);
                let is_last = corner + 1 == indices.end;
                corner_next.push(if is_last { indices.start } else { corner + 1 });
                let is_first = corner == indices.start;
                corner_previous.push(if is_first { indices.end } else { corner } - 1);
            }
        }
        Self {
            vertex_edges: Lists::new(
                mesh.count(Domain::Vertex),
                edges.flat_map(|(ends, edge)| ends.map(|vertex| (vertex, edge))),
            ),
            vertex_corners: Lists::new(
                mesh.count(Domain::Vertex),
                corners
                    .clone()
                    .map(|(corner, index)| (corner.vertex, index)),
            ),
            edge_corners: Lists::new(
                mesh.count(Domain::Edge),
                corners.map(|(corner, index)| (corner.edge, index)),
            ),
            corner_faces,
            corner_next,
            corner_previous,
        }
    }

    pub fn vertex_edges(&self, vertex: u32) -> &[u32] {
        self.vertex_edges.get(vertex)
    }

    /// One for each face around the vertex.
    pub fn vertex_corners(&self, vertex: u32) -> &[u32] {
        self.vertex_corners.get(vertex)
    }

    pub fn vertex_faces(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let corners = self.vertex_corners(vertex).iter();
        corners.map(|corner| self.corner_face(*corner))
    }

    /// The corners that start each side of a face on this edge. One means that it is on a
    /// border, and more than two that the surface is not a simple one.
    pub fn edge_corners(&self, edge: u32) -> &[u32] {
        self.edge_corners.get(edge)
    }

    pub fn edge_faces(&self, edge: u32) -> impl Iterator<Item = u32> + '_ {
        let corners = self.edge_corners(edge).iter();
        corners.map(|corner| self.corner_face(*corner))
    }

    pub fn corner_face(&self, corner: u32) -> u32 {
        self.corner_faces[corner as usize]
    }

    /// The next corner of the same face.
    pub fn next(&self, corner: u32) -> u32 {
        self.corner_next[corner as usize]
    }

    /// The previous corner of the same face.
    pub fn previous(&self, corner: u32) -> u32 {
        self.corner_previous[corner as usize]
    }
}
