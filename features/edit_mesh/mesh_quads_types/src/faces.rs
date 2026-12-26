use crate::net::{Net, in_order};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// Squares and nothing else, that cover a surface.
#[derive(Default)]
pub struct Squares {
    pub places: Vec<Vec3>,
    pub faces: Vec<[u32; 4]>,
    /// The line of the surface that each vertex stays on.
    pub lines: Vec<Option<u32>>,
}

/// Two triangles make a square if they look the same way at least this much, as the cosine of an angle.
const LEAST_FLAT: f32 = 0.3;

/// What two triangles make together.
struct Quad {
    /// From 0 for a square to 1 for a flat one.
    cost: f32,
    triangles: [u32; 2],
    corners: [u32; 4],
}

impl Squares {
    /// Cuts each face of a net in squares from its middle: a face of four sides makes four of them.
    ///
    /// # Arguments
    ///
    /// * `net` - The net.
    pub fn new(net: &Net) -> Self {
        let mut squares = Self::default();
        let mut corners = HashMap::new();
        let mut middles = HashMap::new();
        for face in faces(net) {
            let ends = face.iter().map(|corner| {
                let add = || squares.add(net.place(*corner));
                *corners.entry(*corner).or_insert_with(add)
            });
            let ends: Vec<_> = ends.collect();
            let count = ends.len();
            let sides = (0..count).map(|side| [face[side], face[(side + 1) % count]]);
            let sides = sides.zip((0..count).map(|side| [ends[side], ends[(side + 1) % count]]));
            let sides = sides.map(|(corners, ends)| {
                let add = || squares.cut(ends, net.line(corners));
                *middles.entry(in_order(corners)).or_insert_with(add)
            });
            let sides: Vec<_> = sides.collect();
            let sum: Vec3 = face.iter().map(|corner| net.place(*corner)).sum();
            let middle = squares.add(sum / count as f32);
            let faces = (0..count).map(|end| {
                [
                    ends[end],
                    sides[end],
                    middle,
                    sides[(end + count - 1) % count],
                ]
            });
            squares.faces.extend(faces);
        }
        squares
    }

    /// Adds other ones, that cover something else.
    ///
    /// # Arguments
    ///
    /// * `other` - The other ones.
    pub fn extend(&mut self, other: Self) {
        let first = self.places.len() as u32;
        let faces = other.faces.into_iter();
        self.faces
            .extend(faces.map(|face| face.map(|vertex| vertex + first)));
        self.places.extend(other.places);
        self.lines.extend(other.lines);
    }

    /// Adds a vertex.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    fn add(&mut self, place: Vec3) -> u32 {
        self.places.push(place);
        self.lines.push(None);
        self.places.len() as u32 - 1
    }

    /// Adds the vertex in the middle of an edge.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the edge.
    /// * `line` - The line of the surface that it is a part of.
    fn cut(&mut self, ends: [u32; 2], line: Option<u32>) -> u32 {
        let [one, other] = ends.map(|end| self.places[end as usize]);
        let middle = self.add(one.midpoint(other));
        if line.is_some() {
            for vertex in [ends[0], ends[1], middle] {
                self.lines[vertex as usize] = line;
            }
        }
        middle
    }
}

/// The faces of a net: the squares that two triangles make, the best ones first, then the triangles that are left.
///
/// # Arguments
///
/// * `net` - The net.
fn faces(net: &Net) -> Vec<Vec<u32>> {
    let edges = net
        .edges()
        .into_iter()
        .filter(|ends| net.line(*ends).is_none());
    let mut quads: Vec<_> = edges.filter_map(|ends| quad(net, ends)).collect();
    quads.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    let mut used = HashSet::new();
    let mut faces = Vec::new();
    for quad in quads {
        if !quad.triangles.iter().any(|it| used.contains(it)) {
            used.extend(quad.triangles);
            faces.push(quad.corners.to_vec());
        }
    }
    let left = net.triangles().filter(|(index, _)| !used.contains(index));
    faces.extend(left.map(|(_, corners)| corners.to_vec()));
    faces
}

/// The face without one of the edges. `None` if it is folded or hollow.
///
/// # Arguments
///
/// * `net` - The net.
/// * `ends` - The ends of the edge.
fn quad(net: &Net, ends: [u32; 2]) -> Option<Quad> {
    let [one, other] = net.along(ends)[..] else {
        return None;
    };
    let [from, to] = net.turned(one, ends);
    let [left, right] = [net.apex(one, ends)?, net.apex(other, ends)?];
    let corners = [left, from, right, to];
    let places = corners.map(|corner| net.place(corner));
    let normal = (places[2] - places[0]).cross(places[3] - places[1]);
    let angles = [0, 1, 2, 3].map(|at| {
        let before = places[(at + 3) % 4] - places[at];
        let after = places[(at + 1) % 4] - places[at];
        let is_right = after.cross(before).dot(normal) > 0.0;
        is_right.then(|| {
            before
                .normalize_or_zero()
                .dot(after.normalize_or_zero())
                .abs()
        })
    });
    let way = |a: usize, b: usize, c: usize| {
        let way = (places[b] - places[a]).cross(places[c] - places[a]);
        way.normalize_or_zero()
    };
    if way(0, 1, 3).dot(way(2, 3, 1)) < LEAST_FLAT {
        return None;
    }
    let [Some(a), Some(b), Some(c), Some(d)] = angles else {
        return None;
    };
    (left != right).then_some(Quad {
        cost: a.max(b).max(c).max(d),
        triangles: [one, other],
        corners,
    })
}
