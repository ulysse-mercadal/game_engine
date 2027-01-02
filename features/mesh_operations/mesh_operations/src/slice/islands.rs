use crate::patchwork::Around;
use crate::slice::Lines;
use crate::slice::tracer::Tracer;
use glam::Vec2;
use mesh_tools_types::groups;
use std::collections::{BTreeMap, HashSet};

/// How far from a line a vertex has to be not to be on it, as a part of the length of the line.
const ON_LINE: f32 = 1e-4;

/// The parts that lines cut a face into, as the vertices around each one. Closed lines that touch
/// the others at one vertex at most get links to them, for no part to have a hole. They are left out
/// if nothing can link them, and what was left out does not come back as a link.
///
/// # Arguments
///
/// * `around` - The corners of the face.
/// * `lines` - The lines, that all end on a side or on another line.
/// * `place` - Gives where a vertex is seen.
pub fn parts(around: &Around, mut lines: Lines, place: impl Fn(u32) -> Vec2) -> Vec<Vec<u32>> {
    link(around, &mut lines, &place);
    let mut left_out = HashSet::new();
    loop {
        let parts = Tracer::new(around, &lines, &place).parts();
        let Some((shared, inside, outside)) = parts.iter().find_map(|part| loop_of(part)) else {
            return parts;
        };
        let view = View::new(around, &lines, &place);
        let length = |[a, b]: [u32; 2]| place(a).distance(place(b));
        let cost = |link: [u32; 2]| match left_out.contains(&sorted(link)) {
            true => f32::INFINITY,
            false => length(link) - length([link[0], shared]),
        };
        if let Some(link) = view.best(&inside, &outside, cost) {
            lines.add(link);
            continue;
        }
        let of_loop = |[a, b]: &[u32; 2]| {
            let mut ends = [a, b].into_iter();
            ends.all(|end| *end == shared || inside.contains(end))
        };
        let removed: Vec<_> = lines.edges().filter(of_loop).collect();
        if removed.is_empty() {
            return Vec::new();
        }
        removed.iter().for_each(|edge| lines.remove(*edge));
        left_out.extend(removed.into_iter().map(sorted));
    }
}

/// The ends of a line, the lowest first.
///
/// # Arguments
///
/// * `ends` - The ends.
fn sorted(ends: [u32; 2]) -> [u32; 2] {
    let [a, b] = ends;
    [a.min(b), a.max(b)]
}

/// The first vertex that is twice around a part, with the vertices between both times and the others.
/// `None` if there is none.
///
/// # Arguments
///
/// * `part` - The vertices around the part.
fn loop_of(part: &[u32]) -> Option<(u32, Vec<u32>, Vec<u32>)> {
    let mut last = BTreeMap::new();
    for (index, vertex) in part.iter().enumerate() {
        if let Some(before) = last.insert(*vertex, index) {
            let inside = part[before + 1..index].to_vec();
            let outside = part[..before].iter().chain(&part[index + 1..]).copied();
            let is_apart = |it: &u32| it != vertex && !inside.contains(it);
            let outside = outside.filter(is_apart).collect();
            return Some((*vertex, inside, outside));
        }
    }
    None
}

/// Gives a link to each group of lines that touches no other and no side.
///
/// # Arguments
///
/// * `around` - The corners of the face.
/// * `lines` - The lines.
/// * `place` - Gives where a vertex is seen.
fn link(around: &Around, lines: &mut Lines, place: impl Fn(u32) -> Vec2) {
    let corners: HashSet<_> = around.iter().map(|(vertex, _)| *vertex).collect();
    let (linked, mut islands): (Vec<_>, Vec<_>) = groups_of(lines)
        .into_iter()
        .partition(|group| group.iter().any(|vertex| corners.contains(vertex)));
    let mut linked: Vec<_> = linked.into_iter().flatten().chain(corners).collect();
    linked.sort_unstable();
    linked.dedup();
    while !islands.is_empty() {
        let view = View::new(around, lines, &place);
        islands.sort_by_cached_key(|island| view.distance(island, &linked).to_bits());
        let length = |[a, b]: [u32; 2]| place(a).distance(place(b));
        let links = islands.iter().enumerate();
        let mut links =
            links.filter_map(|(index, island)| Some((index, view.best(island, &linked, length)?)));
        let Some((index, link)) = links.next() else {
            break;
        };
        lines.add(link);
        linked.extend(islands.remove(index));
    }
    let alone: HashSet<_> = islands.into_iter().flatten().collect();
    let edges: Vec<_> = lines.edges().filter(|[a, _]| alone.contains(a)).collect();
    edges.into_iter().for_each(|edge| lines.remove(edge));
}

/// The vertices of the lines that are linked together.
///
/// # Arguments
///
/// * `lines` - The lines.
fn groups_of(lines: &Lines) -> Vec<Vec<u32>> {
    let vertices: Vec<_> = lines.vertices().collect();
    let position = |vertex: u32| vertices.binary_search(&vertex).unwrap_or(0) as u32;
    let links = lines.edges().map(|ends| ends.map(position));
    let group = groups(vertices.len(), links);
    let mut parts: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (vertex, group) in vertices.into_iter().zip(group) {
        parts.entry(group).or_default().push(vertex);
    }
    parts.into_values().collect()
}

/// What hides the vertices of a face from each other.
struct View<P> {
    /// The sides and the lines.
    walls: Vec<[u32; 2]>,
    place: P,
}

impl<P: Fn(u32) -> Vec2> View<P> {
    /// Lists the sides of a face and its lines.
    ///
    /// # Arguments
    ///
    /// * `around` - The corners of the face.
    /// * `lines` - The lines inside of it.
    /// * `place` - Gives where a vertex is seen.
    fn new(around: &Around, lines: &Lines, place: P) -> Self {
        let nexts = around.iter().cycle().skip(1);
        let sides = around.iter().zip(nexts).map(|(a, b)| [a.0, b.0]);
        Self {
            walls: sides.chain(lines.edges()).collect(),
            place,
        }
    }

    /// How far the closest vertices of two lists are.
    ///
    /// # Arguments
    ///
    /// * `some` - The first list.
    /// * `others` - The second one.
    fn distance(&self, some: &[u32], others: &[u32]) -> f32 {
        let places: Vec<_> = others.iter().map(|it| (self.place)(*it)).collect();
        let distances = some.iter().flat_map(|vertex| {
            let place = (self.place)(*vertex);
            places
                .iter()
                .map(move |other| other.distance_squared(place))
        });
        distances.fold(f32::INFINITY, f32::min)
    }

    /// The cheapest line from one of some vertices to one of others that crosses nothing. Those with no finite cost are
    /// left out.
    ///
    /// # Arguments
    ///
    /// * `some` - Where it can start.
    /// * `others` - Where it can end.
    /// * `cost` - Gives the cost of a line.
    fn best(
        &self,
        some: &[u32],
        others: &[u32],
        cost: impl Fn([u32; 2]) -> f32,
    ) -> Option<[u32; 2]> {
        let pairs = some.iter();
        let pairs = pairs.flat_map(|one| others.iter().map(move |other| [*one, *other]));
        let costs = pairs.map(|pair| (cost(pair), pair));
        let mut costs: Vec<_> = costs.filter(|(cost, _)| cost.is_finite()).collect();
        costs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let is_free = |pair: &[u32; 2]| !self.walls.iter().any(|wall| self.meet(*pair, *wall));
        costs.into_iter().map(|(_, pair)| pair).find(is_free)
    }

    /// Whether two lines are the same, or meet somewhere else than at an end that they share.
    ///
    /// # Arguments
    ///
    /// * `line` - The ends of a line.
    /// * `wall` - The ends of the other one.
    fn meet(&self, line: [u32; 2], wall: [u32; 2]) -> bool {
        let [a, b] = line.map(|end| (self.place)(end));
        let [c, d] = wall.map(|end| (self.place)(end));
        let side = |start: Vec2, end: Vec2, point: Vec2| (end - start).perp_dot(point - start);
        let crosses = side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0;
        let length = a.distance_squared(b);
        let is_on_line = |(vertex, place): (u32, Vec2)| {
            let along = (place - a).dot(b - a);
            let is_between = along > 0.0 && along < length;
            !line.contains(&vertex) && is_between && side(a, b, place).abs() <= ON_LINE * length
        };
        let is_same = wall.iter().all(|end| line.contains(end));
        crosses || is_same || wall.into_iter().zip([c, d]).any(is_on_line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use edit_mesh_types::Mix;

    /// Lines that end close to each other on the sides of a face in the shape of an L leave no room for a link. What is
    /// left out then must not come back as one.
    #[test]
    fn a_line_that_nothing_can_link_is_left_out_once() {
        let places = [
            (0.0, 0.0),
            (1.4985, 0.0),
            (1.5015, 0.0),
            (3.0, 0.0),
            (3.0, 1.0),
            (1.002, 1.0),
            (1.0, 1.0),
            (1.0, 1.002),
            (1.0, 3.0),
            (0.500_5, 3.0),
            (0.499_5, 3.0),
            (0.0, 3.0),
            (1.492_5, 0.018),
        ];
        let around: Around = (0..12).map(|vertex| (vertex, Mix::copy(vertex))).collect();
        let mut lines = Lines::default();
        for end in [1, 2, 5, 10] {
            lines.add([end, 12]);
        }
        let parts = parts(&around, lines, |vertex| places[vertex as usize].into());
        assert!(parts.iter().all(|part| loop_of(part).is_none()));
    }
}
