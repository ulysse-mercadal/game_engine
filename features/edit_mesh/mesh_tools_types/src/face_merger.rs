use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use std::cell::Cell;

/// Makes larger faces from those that are next to each other, one edge at a time. The faces stay
/// simple: none gets a hole, or touches itself.
pub struct FaceMerger<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    /// For each corner, those next to it in its face as it is now.
    next: Vec<u32>,
    previous: Vec<u32>,
    /// For each face, another one that it is a part of now, or itself.
    owners: Vec<Cell<u32>>,
    /// A corner of each face, only right for those that own themselves.
    starts: Vec<u32>,
    /// How many sides each face has, only right for those that own themselves.
    sizes: Vec<usize>,
    removed: Vec<bool>,
}

/// Edges next to each other between the same two faces.
struct Border {
    /// The first and the last corner on the side of the first face.
    first: [u32; 2],
    /// The first and the last corner on the other side, which goes the other way.
    second: [u32; 2],
    length: usize,
}

impl<'a> FaceMerger<'a> {
    /// Starts with the faces as they are.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The one to change.
    /// * `topology` - The one of this mesh.
    pub fn new(mesh: &'a EditMesh, topology: &'a Topology) -> Self {
        let corners = 0..mesh.count(Domain::Corner) as u32;
        let starts = mesh.faces().map(|face| face.indices().start);
        Self {
            mesh,
            topology,
            next: corners.clone().map(|it| topology.next(it)).collect(),
            previous: corners.map(|it| topology.previous(it)).collect(),
            owners: (0..mesh.count(Domain::Face) as u32)
                .map(Cell::new)
                .collect(),
            sizes: mesh.faces().map(|face| face.len()).collect(),
            starts: starts.collect(),
            removed: vec![false; mesh.count(Domain::Edge)],
        }
    }

    /// The face that a face is a part of now. It has the number of one of its parts. The way to
    /// it gets shorter each time.
    ///
    /// # Arguments
    ///
    /// * `face` - A face of the mesh.
    pub fn owner(&self, face: u32) -> u32 {
        shortened(&self.owners, face)
    }

    /// Removes an edge, and all those between the same two faces that follow it. Returns the
    /// two faces, the one that stays first. `None` if nothing changed: there are not two faces,
    /// an edge between them has to stay, or the result would not be a simple face.
    ///
    /// # Arguments
    ///
    /// * `edge` - An edge of the mesh.
    /// * `may_go` - Whether an edge can be removed.
    pub fn merge(&mut self, edge: u32, may_go: impl Fn(u32) -> bool) -> Option<[u32; 2]> {
        let [one, other] = *self.topology.edge_corners(edge) else {
            return None;
        };
        let turns_the_same_way = self.mesh.corner_vertex(one) == self.mesh.corner_vertex(other);
        if self.removed[edge as usize] || turns_the_same_way {
            return None;
        }
        let faces = [one, other].map(|it| self.owner(self.topology.corner_face(it)));
        if faces[0] == faces[1] {
            return None;
        }
        let border = self.border([one, other], &may_go)?;
        self.is_simple(&border, faces)
            .then(|| self.join(&border, faces))
    }

    /// Finds the whole border around an edge. `None` if one of its edges has to stay, or if it
    /// goes all around a face.
    ///
    /// # Arguments
    ///
    /// * `corners` - Both sides of the edge.
    /// * `may_go` - Whether an edge can be removed.
    fn border(&self, corners: [u32; 2], may_go: &impl Fn(u32) -> bool) -> Option<Border> {
        let [one, other] = corners;
        let mut border = Border {
            first: [one, one],
            second: [other, other],
            length: 1,
        };
        loop {
            let after = [self.next(border.first[1]), self.previous(border.second[0])];
            if after[0] == border.first[0] || after[1] == border.second[1] {
                return None;
            }
            if self.edge(after[0]) != self.edge(after[1]) {
                break;
            }
            [border.first[1], border.second[0]] = after;
            border.length += 1;
        }
        loop {
            let before = [self.previous(border.first[0]), self.next(border.second[1])];
            if before[0] == border.first[1] || before[1] == border.second[0] {
                return None;
            }
            if self.edge(before[0]) != self.edge(before[1]) {
                break;
            }
            [border.first[0], border.second[1]] = before;
            border.length += 1;
        }
        let mut corners = self.walk(border.first[0]).take(border.length);
        corners
            .all(|corner| may_go(self.edge(corner)))
            .then_some(border)
    }

    /// Whether two faces only touch each other along a border, and leave a face with three sides
    /// or more once it is gone.
    ///
    /// # Arguments
    ///
    /// * `border` - What is between them.
    /// * `faces` - Both faces.
    fn is_simple(&self, border: &Border, faces: [u32; 2]) -> bool {
        let sizes = faces.map(|face| self.sizes[face as usize]);
        let (start, larger) = match sizes[0] < sizes[1] {
            true => (border.first[0], faces[1]),
            false => (border.second[0], faces[0]),
        };
        let shared = self.walk(start).filter(|corner| {
            let vertex = self.mesh.corner_vertex(*corner);
            let mut corners = self.topology.vertex_corners(vertex).iter();
            corners.any(|corner| {
                !self.removed[self.edge(*corner) as usize]
                    && self.owner(self.topology.corner_face(*corner)) == larger
            })
        });
        sizes[0] + sizes[1] >= 2 * border.length + 3 && shared.count() == border.length + 1
    }

    /// Makes one face of two, and returns them, the one that stays first.
    ///
    /// # Arguments
    ///
    /// * `border` - What is between them.
    /// * `faces` - Both faces.
    fn join(&mut self, border: &Border, faces: [u32; 2]) -> [u32; 2] {
        let gone: Vec<_> = self.walk(border.first[0]).take(border.length).collect();
        for corner in gone {
            self.removed[self.mesh.corner_edge(corner) as usize] = true;
        }
        let before = [border.first[0], border.second[0]].map(|it| self.previous(it));
        let after = [border.first[1], border.second[1]].map(|it| self.next(it));
        for (before, after) in [(before[0], after[1]), (before[1], after[0])] {
            self.next[before as usize] = after;
            self.previous[after as usize] = before;
        }
        let [stays, goes] = [faces[0].min(faces[1]), faces[0].max(faces[1])];
        self.owners[goes as usize].set(stays);
        let sides = self.sizes[stays as usize] + self.sizes[goes as usize];
        self.sizes[stays as usize] = sides - 2 * border.length;
        self.starts[stays as usize] = after[0];
        [stays, goes]
    }

    /// The mesh with the faces as they are now, without the vertices that were only inside.
    ///
    /// # Arguments
    ///
    /// * `may_go` - Whether a vertex can leave its faces, once it is only between two edges. It
    ///   gets the vertex, these edges, and the vertices at the other ends of their lines.
    pub fn finish(self, may_go: impl Fn(u32, [u32; 2], [u32; 2]) -> bool) -> EditMesh {
        let (gone, lines) = self.straightened(may_go);
        let mut builder = MeshBuilder::new(self.mesh);
        let vertices = (0..self.mesh.count(Domain::Vertex) as u32).map(|vertex| {
            let edges = self.topology.vertex_edges(vertex);
            let is_inside = !edges.is_empty() && self.edges_left(vertex).next().is_none();
            (!is_inside && !gone[vertex as usize]).then(|| builder.copy_vertex(vertex))
        });
        let vertices: Vec<_> = vertices.collect();
        for edge in 0..self.mesh.count(Domain::Edge) as u32 {
            if self.removed[edge as usize] || lines.first(edge) != edge {
                continue;
            }
            let ends = lines.ends[edge as usize];
            if let [Some(a), Some(b)] = ends.map(|end| vertices[end as usize]) {
                builder.edge([a, b], Mix::copy(edge));
            }
        }
        for face in 0..self.owners.len() as u32 {
            if self.owner(face) != face {
                continue;
            }
            let corners = self.walk(self.starts[face as usize]).filter_map(|corner| {
                let vertex = vertices[self.mesh.corner_vertex(corner) as usize]?;
                Some((vertex, Mix::copy(corner)))
            });
            builder.face(corners, Mix::copy(face));
        }
        builder.finish()
    }

    /// Whether each vertex leaves its faces, and the lines that the edges make without them. The
    /// faces keep three sides at least.
    ///
    /// # Arguments
    ///
    /// * `may_go` - See [`FaceMerger::finish`].
    fn straightened(&self, may_go: impl Fn(u32, [u32; 2], [u32; 2]) -> bool) -> (Vec<bool>, Lines) {
        let mut sizes = self.sizes.clone();
        let mut lines = Lines::new(self.mesh);
        let mut gone = vec![false; self.mesh.count(Domain::Vertex)];
        for vertex in 0..gone.len() as u32 {
            let mut edges = self.edges_left(vertex);
            let (Some(a), Some(b), None) = (edges.next(), edges.next(), edges.next()) else {
                continue;
            };
            let ends = [a, b].map(|edge| lines.other_end(edge, vertex));
            let faces = self.topology.edge_faces(a);
            let faces: Vec<_> = faces.map(|face| self.owner(face)).collect();
            let has_room = faces.iter().all(|face| sizes[*face as usize] > 3);
            let is_open = lines.first(a) != lines.first(b);
            if !faces.is_empty() && is_open && has_room && may_go(vertex, [a, b], ends) {
                gone[vertex as usize] = true;
                lines.join([a, b], vertex);
                faces.iter().for_each(|face| sizes[*face as usize] -= 1);
            }
        }
        (gone, lines)
    }

    /// The edges of a vertex that are not removed.
    ///
    /// # Arguments
    ///
    /// * `vertex` - A vertex of the mesh.
    fn edges_left(&self, vertex: u32) -> impl Iterator<Item = u32> + '_ {
        let edges = self.topology.vertex_edges(vertex).iter().copied();
        edges.filter(|edge| !self.removed[*edge as usize])
    }

    /// The corners of a face as it is now.
    ///
    /// # Arguments
    ///
    /// * `start` - The one to start from.
    fn walk(&self, start: u32) -> impl Iterator<Item = u32> + '_ {
        let next = move |corner: &u32| Some(self.next(*corner)).filter(|next| *next != start);
        std::iter::successors(Some(start), next)
    }

    /// The corner after another one, in its face as it is now.
    ///
    /// # Arguments
    ///
    /// * `corner` - A corner that is still there.
    fn next(&self, corner: u32) -> u32 {
        self.next[corner as usize]
    }

    /// The corner before another one, in its face as it is now.
    ///
    /// # Arguments
    ///
    /// * `corner` - A corner that is still there.
    fn previous(&self, corner: u32) -> u32 {
        self.previous[corner as usize]
    }

    /// The edge from a corner to the next one.
    ///
    /// # Arguments
    ///
    /// * `corner` - A corner of the mesh.
    fn edge(&self, corner: u32) -> u32 {
        self.mesh.corner_edge(corner)
    }
}

/// Edges that became a single one, since the vertices between them left.
struct Lines {
    /// For each edge, another one of its line, or itself for the first one.
    owners: Vec<Cell<u32>>,
    /// The ends of each line, only right for its first edge.
    ends: Vec<[u32; 2]>,
}

impl Lines {
    /// Starts with every edge alone.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn new(mesh: &EditMesh) -> Self {
        let edges = 0..mesh.count(Domain::Edge) as u32;
        Self {
            owners: edges.map(Cell::new).collect(),
            ends: mesh.edges().to_vec(),
        }
    }

    /// The first edge of the line of another one.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    fn first(&self, edge: u32) -> u32 {
        shortened(&self.owners, edge)
    }

    /// The end of a line that is not a vertex.
    ///
    /// # Arguments
    ///
    /// * `edge` - An edge of the line.
    /// * `vertex` - One of its ends.
    fn other_end(&self, edge: u32, vertex: u32) -> u32 {
        let [a, b] = self.ends[self.first(edge) as usize];
        if a == vertex { b } else { a }
    }

    /// Makes one line of two.
    ///
    /// # Arguments
    ///
    /// * `edges` - An edge of each line.
    /// * `vertex` - The end that they share, which leaves.
    fn join(&mut self, edges: [u32; 2], vertex: u32) {
        let [a, b] = edges.map(|edge| self.first(edge));
        let (kept, gone) = (a.min(b), a.max(b));
        let end = self.other_end(gone, vertex);
        for old in &mut self.ends[kept as usize] {
            if *old == vertex {
                *old = end;
            }
        }
        self.owners[gone as usize].set(kept);
    }
}

/// Follows what an element is a part of, until one that is alone. The way to it gets shorter each
/// time.
///
/// # Arguments
///
/// * `owners` - For each element, another one that it is a part of, or itself.
/// * `index` - The element.
fn shortened(owners: &[Cell<u32>], mut index: u32) -> u32 {
    loop {
        let owner = owners[index as usize].get();
        if owner == index {
            return index;
        }
        let next = owners[owner as usize].get();
        owners[index as usize].set(next);
        index = next;
    }
}
