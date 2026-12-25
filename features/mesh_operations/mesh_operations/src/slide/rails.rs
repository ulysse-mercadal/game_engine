//! The ways on both sides of lines of edges.

use super::Glide;
use crate::loops::Chain;
use edit_mesh_types::{EditMesh, Topology};
use glam::Vec3;

/// Where a vertex of a line can go, on each side of it.
#[derive(Clone, Copy, Debug)]
pub struct Rails {
    vertex: u32,
    sides: [Rail; 2],
}

/// One way. It has no length if there is nothing on this side.
#[derive(Clone, Copy, Debug, Default)]
struct Rail {
    edge: Option<u32>,
    way: Vec3,
}

impl Rails {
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
        let rail = self.sides[usize::from(slide < 0.0)];
        Glide {
            vertex: self.vertex,
            edge: rail.edge,
            way: rail.way * slide.abs(),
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

struct Walk<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
}

/// What a face has beside a line, at one of its vertices.
enum Beside {
    /// An edge that leaves the line.
    Edge(u32),
    /// The face has the line on both sides of the vertex. This way goes inside of it.
    Inside(Vec3),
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
        let ways = sides.iter().flatten().map(|beside| match beside {
            Beside::Edge(edge) => self.way(*edge, vertex),
            Beside::Inside(way) => *way,
        });
        let count = sides.iter().flatten().count().max(1) as f32;
        let edges = sides.iter().flatten().map(|beside| match beside {
            Beside::Edge(edge) => Some(*edge),
            Beside::Inside(_) => None,
        });
        let mut edges = edges.collect::<Vec<_>>();
        edges.dedup();
        let edge = match edges[..] {
            [edge] => edge,
            _ => None,
        };
        Rail {
            edge,
            way: ways.sum::<Vec3>() / count,
        }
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
        let (edge_corner, other) = match vertex == from {
            true => {
                let before = self.topology.previous(start);
                (before, before)
            }
            false => (next(start), next(next(start))),
        };
        let other = self.mesh.corner_vertex(other);
        if !around.contains(&Some(other)) {
            return Some(Beside::Edge(self.mesh.corner_edge(edge_corner)));
        }
        let own = self.mesh.position(vertex);
        let ways = around
            .iter()
            .flatten()
            .map(|it| self.mesh.position(*it) - own);
        Some(Beside::Inside(ways.sum()))
    }

    /// The way along an edge.
    ///
    /// # Arguments
    ///
    /// * `edge` - The edge.
    /// * `vertex` - Where to start from.
    fn way(&self, edge: u32, vertex: u32) -> Vec3 {
        let [a, b] = self.mesh.edges()[edge as usize];
        let other = if a == vertex { b } else { a };
        self.mesh.position(other) - self.mesh.position(vertex)
    }
}
