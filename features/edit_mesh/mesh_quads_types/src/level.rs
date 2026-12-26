use crate::lattice::{Frame, flat, nearest_corners, nearest_turns};
use glam::Vec3;

/// There is no need for a level with fewer vertices than this.
const SMALLEST: usize = 16;

/// The last level is the one where fewer vertices than this part can be merged with another one.
const LEAST_MERGED: f32 = 0.1;

/// What keeps the squares from going anywhere around a vertex.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hold {
    #[default]
    Free,
    /// Their sides go along a line, which has this direction.
    Line(Vec3),
    /// One of their corners is there.
    Point,
}

/// A vertex of the surface to cover.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub place: Vec3,
    /// Where the surface looks, with a length of 1.
    pub normal: Vec3,
    /// How much of the surface it stands for.
    pub area: f32,
    pub hold: Hold,
}

/// The neighbors of a vertex, with how much each of them counts.
pub type Links = Vec<(u32, f32)>;

/// Vertices with the ones that are close to them.
pub struct Level {
    pub nodes: Vec<Node>,
    pub links: Vec<Links>,
    /// The vertex of the next level, that has fewer of them, which stands for each one. None if this is the last level.
    pub above: Vec<u32>,
}

impl Level {
    /// Merges pairs of vertices that are close and look the same way. `None` if there are not enough of them.
    pub fn next(&mut self) -> Option<Self> {
        let count = self.nodes.len();
        if count < SMALLEST {
            return None;
        }
        let mut above = vec![None; count];
        let mut nodes = Vec::new();
        for ends in self.pairs() {
            let ends = ends.map(|end| end as usize);
            if ends.iter().any(|end| above[*end].is_some()) {
                continue;
            }
            ends.iter()
                .for_each(|end| above[*end] = Some(nodes.len() as u32));
            nodes.push(merged(ends.map(|end| &self.nodes[end])));
        }
        if (nodes.len() as f32) < count as f32 * LEAST_MERGED {
            return None;
        }
        let above = above.iter().zip(&self.nodes).map(|(above, node)| {
            above.unwrap_or_else(|| {
                nodes.push(*node);
                nodes.len() as u32 - 1
            })
        });
        self.above = above.collect();
        Some(Self {
            links: self.links_above(nodes.len()),
            nodes,
            above: Vec::new(),
        })
    }

    /// The ends of all the links, those that are the best to merge first.
    fn pairs(&self) -> Vec<[u32; 2]> {
        let links = (0..).zip(&self.links);
        let links =
            links.flat_map(|(one, links)| links.iter().map(move |(other, _)| [one, *other]));
        let pairs = links.filter(|[one, other]| one < other).map(|ends| {
            let [one, other] = ends.map(|end| &self.nodes[end as usize]);
            let ratio = (one.area / other.area).min(other.area / one.area);
            (one.normal.dot(other.normal) * ratio, ends)
        });
        let mut pairs: Vec<_> = pairs.collect();
        pairs.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        pairs.into_iter().map(|(_, ends)| ends).collect()
    }

    /// The links between the vertices of the next level.
    ///
    /// # Arguments
    ///
    /// * `count` - How many vertices it has.
    fn links_above(&self, count: usize) -> Vec<Links> {
        let mut all = vec![Links::new(); count];
        for (links, from) in self.links.iter().zip(&self.above) {
            for (other, weight) in links {
                let to = self.above[*other as usize];
                if to != *from {
                    add_link(&mut all[*from as usize], to, *weight);
                }
            }
        }
        all
    }

    /// What the vertices of the next level get, from what those of this one have.
    ///
    /// # Arguments
    ///
    /// * `ways` - Where the squares of each vertex go.
    pub fn ways_above(&self, ways: &[Vec3]) -> Vec<Vec3> {
        let count = self.above.iter().max().map_or(0, |last| *last as usize + 1);
        let mut above: Vec<Option<Node>> = vec![None; count];
        for ((node, way), to) in self.nodes.iter().zip(ways).zip(&self.above) {
            let own = Node {
                place: *way,
                ..*node
            };
            let sum = &mut above[*to as usize];
            *sum = Some(sum.map_or(own, |other| merged_ways([&other, &own])));
        }
        let ways = above
            .into_iter()
            .map(|it| it.map_or(Vec3::X, |it| it.place));
        ways.collect()
    }

    /// Where the squares of a vertex go to be like those of its neighbors.
    ///
    /// # Arguments
    ///
    /// * `index` - The vertex.
    /// * `ways` - Where the squares of each vertex go.
    pub fn way(&self, index: usize, ways: &[Vec3]) -> Vec3 {
        let node = &self.nodes[index];
        if let Hold::Line(way) = node.hold {
            return flat(way, node.normal);
        }
        let mut mean = ways[index];
        let mut total = 0.0;
        for (other, weight) in &self.links[index] {
            let other = *other as usize;
            let normals = [node.normal, self.nodes[other].normal];
            let [own, near] = nearest_turns([mean, ways[other]], normals);
            mean = flat(own * total + near * *weight, node.normal);
            total += weight;
        }
        mean
    }

    /// Where a corner of the squares of a vertex goes to be like those of its neighbors.
    ///
    /// # Arguments
    ///
    /// * `index` - The vertex.
    /// * `ways` - Where the squares of each vertex go.
    /// * `places` - Where a corner of the squares of each vertex is.
    /// * `size` - The side of a square.
    pub fn place(&self, index: usize, ways: &[Vec3], places: &[Vec3], size: f32) -> Vec3 {
        let node = &self.nodes[index];
        if node.hold == Hold::Point {
            return node.place;
        }
        let frame = |index: usize, place: Vec3| Frame {
            place,
            normal: self.nodes[index].normal,
            way: ways[index],
        };
        let mut mean = places[index];
        let mut total = 0.0;
        for (other, weight) in &self.links[index] {
            let other = *other as usize;
            let frames = [&frame(index, mean), &frame(other, places[other])];
            let ends = [node.place, self.nodes[other].place];
            let [own, near] = nearest_corners(frames, ends, size);
            mean = (own * total + near * *weight) / (total + weight);
            total += weight;
            mean -= node.normal * node.normal.dot(mean - node.place);
        }
        if let Hold::Line(way) = node.hold {
            mean = node.place + way * way.dot(mean - node.place);
        }
        frame(index, mean).nearest(node.place, size)
    }
}

/// Adds a link, or makes it count more.
///
/// # Arguments
///
/// * `links` - Those of a vertex.
/// * `other` - The other end.
/// * `weight` - How much it counts.
fn add_link(links: &mut Links, other: u32, weight: f32) {
    match links.iter_mut().find(|(known, _)| *known == other) {
        Some((_, sum)) => *sum += weight,
        None => links.push((other, weight)),
    }
}

/// The vertex that stands for two of them.
///
/// # Arguments
///
/// * `nodes` - The two.
fn merged(nodes: [&Node; 2]) -> Node {
    let [one, other] = nodes;
    let area = one.area + other.area;
    let normal = one.normal * one.area + other.normal * other.area;
    Node {
        place: (one.place * one.area + other.place * other.area) / area,
        normal: normal.try_normalize().unwrap_or(one.normal),
        area,
        hold: match [one.hold, other.hold] {
            [Hold::Line(way), _] | [_, Hold::Line(way)] => Hold::Line(way),
            _ => Hold::Free,
        },
    }
}

/// The same for vertices that have the direction of their squares in place of where they are.
///
/// # Arguments
///
/// * `nodes` - The two.
fn merged_ways(nodes: [&Node; 2]) -> Node {
    let [one, other] = nearest_turns(nodes.map(|it| it.place), nodes.map(|it| it.normal));
    let merged = merged(nodes);
    let way = one * nodes[0].area + other * nodes[1].area;
    Node {
        place: flat(way, merged.normal),
        ..merged
    }
}
