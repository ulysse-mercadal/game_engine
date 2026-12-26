use crate::level::Hold;
use crate::net::in_order;
use edit_mesh_types::EditMesh;
use glam::Vec3;
use mesh_tools_types::groups;
use std::collections::{BTreeMap, HashMap};

/// Two parts of a line make a corner if they are not as opposite as this, as the cosine of their angle.
const STRAIGHT: f32 = -0.8;

/// Edges of a surface that have to stay. They make lines, that stop where they turn, where they meet and where they end.
pub struct Lines {
    /// The line that each edge is a part of, from its ends, the lowest one first.
    pub line_of: HashMap<[u32; 2], u32>,
    /// What keeps each vertex of the surface.
    pub holds: Vec<Hold>,
    /// Where the edges of each line are.
    edges: BTreeMap<u32, Vec<[Vec3; 2]>>,
}

impl Lines {
    /// Follows edges from one to the next.
    ///
    /// # Arguments
    ///
    /// * `edges` - The ends of the edges that stay.
    /// * `places` - Where all the vertices of the surface are.
    /// * `is_corner` - Whether a line always stops at a vertex, from its number.
    pub fn new(edges: &[[u32; 2]], places: &[Vec3], is_corner: impl Fn(u32) -> bool) -> Self {
        let mut around = vec![Vec::new(); places.len()];
        for (index, [one, other]) in (0..).zip(edges) {
            around[*one as usize].push((index, *other));
            around[*other as usize].push((index, *one));
        }
        let holds = (0..).zip(&around).map(|(vertex, around)| {
            if is_corner(vertex) {
                return Hold::Point;
            }
            let place = places[vertex as usize];
            let ways = around.iter().map(|(_, end)| places[*end as usize] - place);
            hold(&ways.map(Vec3::normalize_or_zero).collect::<Vec<_>>())
        });
        let holds: Vec<_> = holds.collect();
        let links = around.iter().zip(&holds).filter_map(|(around, hold)| {
            let [(one, _), (other, _)] = around[..] else {
                return None;
            };
            matches!(hold, Hold::Line(_)).then_some([one, other])
        });
        let numbers = groups(edges.len(), links);
        let mut all = BTreeMap::<u32, Vec<_>>::new();
        for (ends, line) in edges.iter().zip(&numbers) {
            let ends = ends.map(|end| places[end as usize]);
            all.entry(*line).or_default().push(ends);
        }
        Self {
            line_of: edges.iter().copied().map(in_order).zip(numbers).collect(),
            holds,
            edges: all,
        }
    }

    /// How many vertices cannot move at all.
    pub fn corner_count(&self) -> usize {
        let corners = self.holds.iter().filter(|hold| **hold == Hold::Point);
        corners.count()
    }

    /// How long a line is.
    ///
    /// # Arguments
    ///
    /// * `line` - Its number.
    pub fn length(&self, line: u32) -> f32 {
        let edges = self.edges.get(&line).into_iter().flatten();
        edges.map(|[from, to]| from.distance(*to)).sum()
    }

    /// The closest place of a line.
    ///
    /// # Arguments
    ///
    /// * `line` - Its number.
    /// * `place` - Where to look from.
    pub fn nearest(&self, line: u32, place: Vec3) -> Vec3 {
        let edges = self.edges.get(&line).into_iter().flatten();
        let places = edges.map(|[from, to]| {
            let way = *to - *from;
            let share = (place - *from).dot(way) / way.length_squared().max(f32::MIN_POSITIVE);
            *from + way * share.clamp(0.0, 1.0)
        });
        let distance = |other: &Vec3| other.distance_squared(place);
        let nearest = places.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        nearest.unwrap_or(place)
    }
}

/// The sharp edges of a mesh without the short lines, if they are too many to all be followed: those of a rough surface.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `sharp` - The ends of its sharp edges.
/// * `size` - The side of a square. Shorter lines are left out.
/// * `most` - How many corners the lines can have before that.
pub fn worth_following(
    mesh: &EditMesh,
    mut sharp: Vec<[u32; 2]>,
    size: f32,
    most: usize,
) -> Vec<[u32; 2]> {
    let lines = Lines::new(&sharp, mesh.positions(), |_| false);
    if lines.corner_count() > most {
        let lengths: BTreeMap<_, _> = lines
            .edges
            .keys()
            .map(|it| (*it, lines.length(*it)))
            .collect();
        sharp.retain(|ends| lengths[&lines.line_of[&in_order(*ends)]] >= size);
    }
    sharp
}

/// What keeps the squares around a vertex.
///
/// # Arguments
///
/// * `ways` - Where the lines that have to stay go from there.
fn hold(ways: &[Vec3]) -> Hold {
    match *ways {
        [] => Hold::Free,
        [one, other] if one.dot(other) < STRAIGHT => Hold::Line((one - other).normalize_or_zero()),
        _ => Hold::Point,
    }
}
