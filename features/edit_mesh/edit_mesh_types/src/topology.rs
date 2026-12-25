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
    /// Sorts items by list, all of them in a single vector. Each start moves to the end
    /// of its list while it is filled, and so becomes that end.
    ///
    /// # Arguments
    ///
    /// * `count` - How many lists there are.
    /// * `links` - Each item, after the list where it goes.
    fn new(count: usize, links: impl Iterator<Item = (u32, u32)> + Clone) -> Self {
        let mut starts = vec![0; count + 1];
        for (list, _) in links.clone() {
            starts[list as usize + 1] += 1;
        }
        for list in 0..count {
            starts[list + 1] += starts[list];
        }
        let mut items = vec![0; starts[count] as usize];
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

    /// The items of a list.
    ///
    /// # Arguments
    ///
    /// * `list` - The number of the list.
    fn get(&self, list: u32) -> &[u32] {
        let list = list as usize;
        let start = list.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.items[start as usize..self.ends[list] as usize]
    }
}

impl Topology {
    /// Finds what touches what in a mesh. It has to be done again when the edges or the
    /// faces change, but not when vertices move.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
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

    /// The edges that end at a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this vertex.
    pub fn vertex_edges(&self, vertex: u32) -> &[u32] {
        self.vertex_edges.get(vertex)
    }

    /// The corners at a vertex, one for each face around it.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this vertex.
    pub fn vertex_corners(&self, vertex: u32) -> &[u32] {
        self.vertex_corners.get(vertex)
    }

    /// The faces around a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this vertex.
    pub fn vertex_faces(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let corners = self.vertex_corners(vertex).iter();
        corners.map(|corner| self.corner_face(*corner))
    }

    /// The corners that start each side of a face on this edge. One means that it is on a
    /// border, and more than two that the surface is not a simple one.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this edge.
    pub fn edge_corners(&self, edge: u32) -> &[u32] {
        self.edge_corners.get(edge)
    }

    /// The faces on each side of an edge.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this edge.
    pub fn edge_faces(&self, edge: u32) -> impl Iterator<Item = u32> + '_ {
        let corners = self.edge_corners(edge).iter();
        corners.map(|corner| self.corner_face(*corner))
    }

    /// The face that has a corner.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this corner.
    pub fn corner_face(&self, corner: u32) -> u32 {
        self.corner_faces[corner as usize]
    }

    /// The next corner of the same face.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this corner.
    pub fn next(&self, corner: u32) -> u32 {
        self.corner_next[corner as usize]
    }

    /// The previous corner of the same face.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    ///
    /// # Panics
    ///
    /// Panics if the mesh does not have this corner.
    pub fn previous(&self, corner: u32) -> u32 {
        self.corner_previous[corner as usize]
    }
}
