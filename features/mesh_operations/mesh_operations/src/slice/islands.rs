use crate::common::groups;
use crate::patchwork::Around;
use crate::slice::Lines;
use glam::Vec2;
use std::collections::{BTreeMap, HashSet};

/// How far from a line a vertex has to be not to be on it, as a part of the length of the line.
const ON_LINE: f32 = 1e-4;

/// Links the closed lines that touch no side of a face to the others, by two new lines each, so that
/// they cut the face in parts without a hole. A line is taken away if there is no way to link it.
///
/// # Arguments
///
/// * `around` - The corners of the face.
/// * `lines` - The lines, that all end on a side or on another line.
/// * `place` - Gives where a vertex is seen.
pub fn link_islands(around: &Around, lines: &mut Lines, place: impl Fn(u32) -> Vec2) {
    let corners: HashSet<_> = around.iter().map(|(vertex, _)| *vertex).collect();
    let mut islands = parts(lines);
    islands.retain(|island| !island.iter().any(|vertex| corners.contains(vertex)));
    if islands.is_empty() {
        return;
    }
    let nexts = around.iter().cycle().skip(1);
    let sides = around.iter().zip(nexts).map(|(a, b)| [a.0, b.0]);
    let mut view = View {
        walls: sides.chain(lines.edges()).collect(),
        place,
    };
    let is_alone: HashSet<_> = islands.iter().flatten().copied().collect();
    let linked = lines.vertices().filter(|vertex| !is_alone.contains(vertex));
    let mut linked: Vec<_> = corners.iter().copied().chain(linked).collect();
    linked.sort_unstable();
    linked.dedup();
    while !islands.is_empty() {
        let distance = |island: &Vec<u32>| view.distance(island, &linked);
        let distances = islands.iter().map(distance).enumerate();
        let nearest = distances.min_by(|a, b| a.1.total_cmp(&b.1));
        let island = islands.swap_remove(nearest.map_or(0, |(index, _)| index));
        match view.links(&island, &linked) {
            Some(links) => {
                links.into_iter().for_each(|link| lines.add(link));
                view.walls.extend(links);
                linked.extend(island);
            }
            None => {
                let edges: Vec<_> = lines.edges().collect();
                let edges = edges.into_iter().filter(|[a, _]| island.contains(a));
                edges.for_each(|edge| lines.remove(edge));
            }
        }
    }
}

/// The vertices of the lines that are linked together.
///
/// # Arguments
///
/// * `lines` - The lines.
fn parts(lines: &Lines) -> Vec<Vec<u32>> {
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
    /// How far the closest vertices of two lists are.
    ///
    /// # Arguments
    ///
    /// * `some` - The first list.
    /// * `others` - The second one.
    fn distance(&self, some: &[u32], others: &[u32]) -> f32 {
        let places: Vec<_> = others.iter().map(|vertex| (self.place)(*vertex)).collect();
        let distances = some.iter().flat_map(|vertex| {
            let place = (self.place)(*vertex);
            places
                .iter()
                .map(move |other| other.distance_squared(place))
        });
        distances.fold(f32::INFINITY, f32::min)
    }

    /// Two short lines from an island to other vertices, that cross nothing. The second one starts
    /// far from the first one.
    ///
    /// # Arguments
    ///
    /// * `island` - The vertices of the island.
    /// * `others` - The ones to link it to.
    fn links(&self, island: &[u32], others: &[u32]) -> Option<[[u32; 2]; 2]> {
        let pairs = island.iter();
        let pairs = pairs.flat_map(|one| others.iter().map(move |other| [*one, *other]));
        let pairs: Vec<_> = pairs.collect();
        let length = |[a, b]: [u32; 2]| (self.place)(a).distance((self.place)(b));
        let first = self.best(&pairs, length, &[])?;
        let is_apart = |pair: &&[u32; 2]| pair[0] != first[0] && pair[1] != first[1];
        let apart: Vec<_> = pairs.iter().filter(is_apart).copied().collect();
        let cost = |pair: [u32; 2]| length(pair) - length([pair[0], first[0]]);
        let second = self.best(&apart, cost, &[first])?;
        Some([first, second])
    }

    /// The cheapest line that crosses nothing.
    ///
    /// # Arguments
    ///
    /// * `pairs` - The ends of the lines to choose from.
    /// * `cost` - Gives the cost of a line.
    /// * `more` - Other lines not to cross.
    fn best(
        &self,
        pairs: &[[u32; 2]],
        cost: impl Fn([u32; 2]) -> f32,
        more: &[[u32; 2]],
    ) -> Option<[u32; 2]> {
        let mut costs: Vec<_> = pairs.iter().map(|pair| (cost(*pair), *pair)).collect();
        costs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let is_free = |pair: &[u32; 2]| {
            let mut walls = self.walls.iter().chain(more);
            !walls.any(|wall| self.meet(*pair, *wall))
        };
        costs.into_iter().map(|(_, pair)| pair).find(is_free)
    }

    /// Whether two lines meet somewhere else than at an end that they share.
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
        crosses || wall.into_iter().zip([c, d]).any(is_on_line)
    }
}
