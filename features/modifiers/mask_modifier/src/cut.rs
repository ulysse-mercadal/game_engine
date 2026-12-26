use edit_mesh_types::{EditMesh, MeshBuilder, Mix};
use std::collections::HashMap;

/// Cuts a mesh along the line where a value of its vertices goes across zero, and only keeps one side.
pub struct Cut<'a> {
    mesh: &'a EditMesh,
    above: &'a [f32],
    /// Whether each vertex stays.
    is_kept: Vec<bool>,
    /// Whether what is left of a face stays in one piece.
    joins_pieces: bool,
    builder: MeshBuilder<'a>,
    /// The new vertex of each one that stays, or that is on the line.
    vertices: Vec<Option<u32>>,
    /// The new vertices in the middle of edges.
    middles: HashMap<[u32; 2], u32>,
}

impl<'a> Cut<'a> {
    /// Starts with the vertices that stay.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `above` - The value of each vertex.
    /// * `stays` - Whether a vertex with this value stays.
    pub fn new(mesh: &'a EditMesh, above: &'a [f32], stays: impl Fn(f32) -> bool) -> Self {
        let is_kept: Vec<_> = above.iter().map(|above| stays(*above)).collect();
        let mut builder = MeshBuilder::new(mesh);
        let vertices = (0..).zip(&is_kept);
        let vertices = vertices.map(|(it, is_kept)| is_kept.then(|| builder.copy_vertex(it)));
        Self {
            mesh,
            above,
            vertices: vertices.collect(),
            is_kept,
            joins_pieces: false,
            builder,
            middles: HashMap::new(),
        }
    }

    /// Leaves each face in one piece, even if corners that stay are between others that go. The other
    /// side of a cut in pieces needs it, to have everything that they do not.
    ///
    /// # Arguments
    ///
    /// * `joins_pieces` - Whether to do it.
    pub fn in_one_piece(mut self, joins_pieces: bool) -> Self {
        self.joins_pieces = joins_pieces;
        self
    }

    /// The mesh that is left.
    pub fn finish(mut self) -> EditMesh {
        for (edge, ends) in (0..).zip(self.mesh.edges()) {
            let [a, b] = ends.map(|end| self.stays(end));
            let ends = match (a, b) {
                (true, true) => ends.map(|end| self.vertices[end as usize].unwrap_or_default()),
                (true, false) => [self.start(ends[0]), self.crossing(ends[0], ends[1]).0],
                (false, true) => [self.crossing(ends[1], ends[0]).0, self.start(ends[1])],
                (false, false) => continue,
            };
            self.builder.edge(ends, Mix::copy(edge));
        }
        for face in 0..self.mesh.faces().len() as u32 {
            for piece in self.pieces(face) {
                self.builder.face(piece, Mix::copy(face));
            }
        }
        self.builder.finish()
    }

    /// Whether a vertex stays.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The old vertex.
    fn stays(&self, vertex: u32) -> bool {
        self.is_kept[vertex as usize]
    }

    /// The new vertex of one that stays.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The old vertex.
    fn start(&self, vertex: u32) -> u32 {
        self.vertices[vertex as usize].unwrap_or_default()
    }

    /// The vertex where an edge goes across the line, and how far it is from its first end.
    ///
    /// # Arguments
    ///
    /// * `inside` - The end that stays.
    /// * `outside` - The other end.
    fn crossing(&mut self, inside: u32, outside: u32) -> (u32, f32) {
        let [high, low] = [inside, outside].map(|end| self.above[end as usize]);
        if high == 0.0 {
            return (self.start(inside), 0.0);
        }
        let builder = &mut self.builder;
        if low == 0.0 {
            let vertex = &mut self.vertices[outside as usize];
            return (
                *vertex.get_or_insert_with(|| builder.copy_vertex(outside)),
                1.0,
            );
        }
        let amount = high / (high - low);
        let place = self
            .mesh
            .position(inside)
            .lerp(self.mesh.position(outside), amount);
        let add = || builder.vertex(place, Mix::between(inside, outside, amount));
        (
            *self.middles.entry([inside, outside]).or_insert_with(add),
            amount,
        )
    }

    /// What is left of a face: a piece for each group of corners that stay and follow each other,
    /// or a single one.
    ///
    /// # Arguments
    ///
    /// * `face` - The old face.
    fn pieces(&mut self, face: u32) -> Vec<Vec<(u32, Mix)>> {
        let face = self.mesh.face(face);
        let mut corners: Vec<_> = face.vertices().zip(face.indices()).collect();
        let Some(first) = corners.iter().position(|(vertex, _)| !self.stays(*vertex)) else {
            let whole = corners.iter();
            return vec![
                whole
                    .map(|it| (self.start(it.0), Mix::copy(it.1)))
                    .collect(),
            ];
        };
        corners.rotate_left(first);
        corners.push(corners[0]);
        let mut pieces = Vec::new();
        for pair in corners.windows(2) {
            let [(a, one), (b, other)] = [pair[0], pair[1]];
            let [a_stays, b_stays] = [a, b].map(|vertex| self.stays(vertex));
            if b_stays && !a_stays {
                let (vertex, amount) = self.crossing(b, a);
                pieces.push(vec![(vertex, Mix::between(other, one, amount))]);
            }
            let next = match (a_stays, b_stays) {
                (_, true) => (self.start(b), Mix::copy(other)),
                (true, false) => {
                    let (vertex, amount) = self.crossing(a, b);
                    (vertex, Mix::between(one, other, amount))
                }
                (false, false) => continue,
            };
            pieces
                .last_mut()
                .into_iter()
                .for_each(|piece: &mut Vec<_>| piece.push(next.clone()));
        }
        match self.joins_pieces {
            true => vec![pieces.concat()],
            false => pieces,
        }
    }
}
