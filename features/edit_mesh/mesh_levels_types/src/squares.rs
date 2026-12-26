use edit_mesh_types::{Domain, EditMesh, Relief};

/// Which vertices and which faces of a level are in the square of each corner of the first mesh, see [`Relief`].
pub struct Squares {
    level: u32,
    /// The vertex of each point.
    points: Vec<u32>,
    /// What is between the points.
    cells: Vec<Cell>,
    /// Where the points of each vertex start in `sharing`, then where the last ones end.
    starts: Vec<u32>,
    /// The points of each vertex: those on the side of a square are in several ones.
    sharing: Vec<u32>,
}

/// A small face in a square.
#[derive(Clone, Copy)]
struct Cell {
    face: u32,
    /// Which place of [`AROUND`] its first corner is at.
    turn: u32,
}

/// The places of the four corners of a cell, in the order of the corners of its face.
const AROUND: [[usize; 2]; 4] = [[0, 0], [1, 0], [1, 1], [0, 1]];

impl Squares {
    /// Those of the first level: each corner of the mesh gave a face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh of this level.
    pub fn first(mesh: &EditMesh) -> Self {
        let faces = mesh.count(Domain::Face) as u32;
        let points = (0..faces).flat_map(|face| {
            let corners: Vec<_> = mesh.face(face).vertices().collect();
            [corners[0], corners[1], corners[3], corners[2]]
        });
        let cells = (0..faces).map(|face| Cell { face, turn: 0 });
        Self::with_sharing(1, points.collect(), cells.collect(), mesh)
    }

    /// Those of the next level.
    ///
    /// # Arguments
    ///
    /// * `coarse` - The mesh of this level.
    /// * `fine` - The one of the next level.
    pub fn next(&self, coarse: &EditMesh, fine: &EditMesh) -> Self {
        let level = self.level + 1;
        let (old_side, side) = (Relief::side(self.level), Relief::side(level));
        let width = side - 1;
        let squares = self.points.len() / Relief::points(self.level);
        let mut points = vec![0; squares * Relief::points(level)];
        let mut cells = vec![Cell { face: 0, turn: 0 }; squares * Relief::cells(level)];
        let [vertices, edges] = [Domain::Vertex, Domain::Edge].map(|it| coarse.count(it) as u32);
        for (index, vertex) in self.points.iter().enumerate() {
            let square = index / Relief::points(self.level);
            let inside = index % Relief::points(self.level);
            let [column, row] = [inside % old_side * 2, inside / old_side * 2];
            points[square * Relief::points(level) + row * side + column] = *vertex;
        }
        for (index, cell) in self.cells.iter().enumerate() {
            let square = index / Relief::cells(self.level);
            let inside = index % Relief::cells(self.level);
            let place = [inside % (old_side - 1) * 2, inside / (old_side - 1) * 2];
            let first_point = square * Relief::points(level);
            let mut point = |[column, row]: [usize; 2], vertex| {
                points[first_point + row * side + column] = vertex;
            };
            point(place.map(|it| it + 1), vertices + edges + cell.face);
            for (nth, corner) in (0..).zip(coarse.face(cell.face).indices()) {
                let turn = (nth + cell.turn) % 4;
                let [from, to] = [turn, (turn + 1) % 4].map(|it| AROUND[it as usize]);
                let middle = [0, 1].map(|axis| place[axis] + from[axis] + to[axis]);
                point(middle, vertices + coarse.corner_edge(corner));
                let [column, row] = [0, 1].map(|axis| place[axis] + from[axis]);
                cells[square * Relief::cells(level) + row * width + column] =
                    Cell { face: corner, turn };
            }
        }
        Self::with_sharing(level, points, cells, fine)
    }

    /// Finds which points are the same vertex.
    ///
    /// # Arguments
    ///
    /// * `level` - The level.
    /// * `points` - The vertex of each point.
    /// * `cells` - What is between them.
    /// * `mesh` - The mesh of the level.
    fn with_sharing(level: u32, points: Vec<u32>, cells: Vec<Cell>, mesh: &EditMesh) -> Self {
        let mut starts = vec![0; mesh.count(Domain::Vertex) + 1];
        for vertex in &points {
            starts[*vertex as usize + 1] += 1;
        }
        for vertex in 1..starts.len() {
            starts[vertex] += starts[vertex - 1];
        }
        let mut next = starts.clone();
        let mut sharing = vec![0; points.len()];
        for (point, vertex) in (0..).zip(&points) {
            let place = &mut next[*vertex as usize];
            sharing[*place as usize] = point;
            *place += 1;
        }
        Self {
            level,
            points,
            cells,
            starts,
            sharing,
        }
    }

    /// The level that they are for.
    pub fn level(&self) -> u32 {
        self.level
    }

    /// The vertex of each point, one corner of the first mesh after the other.
    pub fn points(&self) -> &[u32] {
        &self.points
    }

    /// The face of each cell, in the same order.
    pub fn faces(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        self.cells.iter().map(|cell| cell.face)
    }

    /// All the points that are a vertex. None for a vertex without a face.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    pub fn points_of(&self, vertex: usize) -> &[u32] {
        &self.sharing[self.starts[vertex] as usize..self.starts[vertex + 1] as usize]
    }
}
