//! The ways on both sides of lines of edges.

use super::Glide;
use crate::into_face::{IntoFace, along_edge, into_face};
use crate::loops::Chain;
use edit_mesh_types::{EditMesh, Topology};
use glam::Vec3;

/// Where a vertex of a line can go, on each side of it.
#[derive(Clone, Debug)]
pub struct Rails {
    vertex: u32,
    sides: [Rail; 2],
}

/// The mean of some ways. It has no length if there is none.
#[derive(Clone, Debug, Default)]
pub struct Rail {
    pub way: Vec3,
    /// Each of these ways, on every face that has it.
    pub parts: Vec<Vec<IntoFace>>,
}

impl Rail {
    /// The mean of these ways.
    ///
    /// # Arguments
    ///
    /// * `parts` - Each way, on every face that has it.
    pub fn new(parts: Vec<Vec<IntoFace>>) -> Self {
        let ways = parts.iter().filter_map(|part| Some(part.first()?.way));
        let way = ways.sum::<Vec3>() / parts.len().max(1) as f32;
        Self { way, parts }
    }
}

impl Rails {
    /// The vertex that has these ways.
    pub fn vertex(&self) -> u32 {
        self.vertex
    }

    /// How far the vertex can go on a side.
    ///
    /// # Arguments
    ///
    /// * `side` - 0 or 1.
    pub fn way(&self, side: usize) -> Vec3 {
        self.sides[side].way
    }

    /// Whether the vertex can go somewhere.
    pub fn can_move(&self) -> bool {
        self.sides.iter().any(|side| side.way != Vec3::ZERO)
    }

    /// Where the vertex goes.
    ///
    /// # Arguments
    ///
    /// * `slide` - From -1, the end of the second side, to 1, the end of the first one.
    pub fn at(&self, slide: f32) -> Glide {
        Glide {
            vertex: self.vertex,
            rail: self.sides[usize::from(slide < 0.0)].clone(),
            part: slide.abs(),
        }
    }

    /// The same with the other side first.
    fn swapped(self) -> Self {
        let [first, second] = self.sides;
        Self {
            sides: [second, first],
            ..self
        }
    }
}

/// The ways of every vertex of some lines. The first sides of all the lines are on the same side of
/// the first line, as well as they can.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `lines` - The lines.
pub fn all_rails(mesh: &EditMesh, topology: &Topology, lines: &[Chain]) -> Vec<Rails> {
    let mut all = Vec::new();
    let mut wanted = Vec3::ZERO;
    for line in lines {
        let walk = Walk { mesh, topology };
        let rails = walk.line(line);
        let side: Vec3 = rails.iter().map(|it| it.way(0) - it.way(1)).sum();
        if wanted == Vec3::ZERO {
            wanted = side;
        }
        match side.dot(wanted) < 0.0 {
            true => all.extend(rails.into_iter().map(Rails::swapped)),
            false => all.extend(rails),
        }
    }
    all
}

/// What a face has beside a line, at one of its vertices.
struct Beside {
    /// The edge that leaves the line. `None` if the face has the line on both sides of the vertex: the
    /// way then goes inside of it.
    edge: Option<u32>,
    ways: Vec<IntoFace>,
}

struct Walk<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
}

impl Walk<'_> {
    /// The ways of the vertices of a line, from the first to the last.
    ///
    /// # Arguments
    ///
    /// * `line` - The line.
    fn line(&self, line: &Chain) -> Vec<Rails> {
        let vertices = &line.vertices;
        let count = vertices.len();
        let at = |index: usize| vertices[index % count];
        let rails = (0..count).map(|index| {
            let before = (line.is_closed || index > 0).then(|| at(index + count - 1));
            let after = (line.is_closed || index + 1 < count).then(|| at(index + 1));
            let around = [before, after];
            Rails {
                vertex: vertices[index],
                sides: [0, 1].map(|side| self.rail(vertices[index], around, side)),
            }
        });
        rails.collect()
    }

    /// The way of a vertex on one side of its line.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    /// * `around` - The vertices of the line before it and after it.
    /// * `side` - 0 for the side of the faces that go along the line, 1 for those that go the other
    ///   way.
    fn rail(&self, vertex: u32, around: [Option<u32>; 2], side: usize) -> Rail {
        let [before, after] = around;
        let is_backwards = side == 1;
        let sides = [
            before.and_then(|other| self.beside([other, vertex], vertex, is_backwards, around)),
            after.and_then(|other| self.beside([vertex, other], vertex, is_backwards, around)),
        ];
        let mut parts: Vec<_> = sides.into_iter().flatten().collect();
        parts.dedup_by_key(|part| part.edge);
        Rail::new(parts.into_iter().map(|part| part.ways).collect())
    }

    /// What the face on one side of an edge of the line has beside a vertex.
    ///
    /// # Arguments
    ///
    /// * `ends` - The edge, in the order of the line.
    /// * `vertex` - One of these ends.
    /// * `is_backwards` - Whether to look at the face that goes from the second end to the first.
    /// * `around` - The vertices of the line before `vertex` and after it.
    fn beside(
        &self,
        ends: [u32; 2],
        vertex: u32,
        is_backwards: bool,
        around: [Option<u32>; 2],
    ) -> Option<Beside> {
        let [from, to] = if is_backwards {
            [ends[1], ends[0]]
        } else {
            ends
        };
        let corners = self.topology.vertex_corners(from).iter().copied();
        let next = |corner| self.topology.next(corner);
        let start = corners.into_iter();
        let mut start = start.filter(|it| self.mesh.corner_vertex(next(*it)) == to);
        let start = start.next()?;
        let before = self.topology.previous(start);
        let (corner, edge_corner, other) = match vertex == from {
            true => (start, before, before),
            false => (next(start), next(start), next(next(start))),
        };
        let other = self.mesh.corner_vertex(other);
        if around.contains(&Some(other)) {
            let way = into_face(self.mesh, self.topology, corner);
            return Some(Beside {
                edge: None,
                ways: way.into_iter().collect(),
            });
        }
        let edge = self.mesh.corner_edge(edge_corner);
        Some(Beside {
            edge: Some(edge),
            ways: along_edge(self.mesh, self.topology, edge, vertex),
        })
    }
}
