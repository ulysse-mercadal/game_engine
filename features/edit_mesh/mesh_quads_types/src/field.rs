use crate::lattice::{Frame, flat};
use crate::level::{Hold, Level, Links, Node};
use glam::{Quat, Vec3};

/// How many times each vertex follows its neighbors at each level.
const TIMES: usize = 6;

/// The squares around each vertex, that go the same way as those of its neighbors as much as they can. This is the method
/// of Jakob, Tarini, Panozzo and Sorkine-Hornung in "Instant field-aligned meshes".
///
/// # Arguments
///
/// * `nodes` - The vertices.
/// * `links` - The neighbors of each one.
/// * `size` - The side of a square.
/// * `turn` - How far the squares are turned at first, in radians. Another one can give another result.
pub fn frames(nodes: Vec<Node>, links: Vec<Links>, size: f32, turn: f32) -> Vec<Frame> {
    let mut levels = vec![Level {
        nodes,
        links,
        above: Vec::new(),
    }];
    while let Some(next) = levels.last_mut().and_then(Level::next) {
        levels.push(next);
    }
    let mut ways = vec![ways(&levels, turn)];
    for level in &levels[..levels.len() - 1] {
        let above = level.ways_above(&ways[ways.len() - 1]);
        ways.push(above);
    }
    let places = places(&levels, &ways, size);
    let nodes = levels[0].nodes.iter().zip(&ways[0]).zip(places);
    let frames = nodes.map(|((node, way), place)| Frame {
        place,
        normal: node.normal,
        way: *way,
    });
    frames.collect()
}

/// Where the squares of each vertex go, found with the fewest vertices first.
///
/// # Arguments
///
/// * `levels` - The vertices, then fewer and fewer of them.
/// * `turn` - How far the squares are turned at first, in radians.
fn ways(levels: &[Level], turn: f32) -> Vec<Vec3> {
    let first = |node: &Node| match node.hold {
        Hold::Line(way) => flat(way, node.normal),
        Hold::Free | Hold::Point => {
            Quat::from_axis_angle(node.normal, turn) * node.normal.any_orthonormal_vector()
        }
    };
    let mut ways: Vec<Vec3> = Vec::new();
    for level in levels.iter().rev() {
        let above = level.above.iter().zip(&level.nodes);
        ways = match level.above.is_empty() {
            true => level.nodes.iter().map(first).collect(),
            false => above
                .map(|(above, node)| flat(ways[*above as usize], node.normal))
                .collect(),
        };
        for index in (0..TIMES).flat_map(|_| 0..level.nodes.len()) {
            ways[index] = level.way(index, &ways);
        }
    }
    ways
}

/// Where a corner of the squares of each vertex is, found with the fewest vertices first.
///
/// # Arguments
///
/// * `levels` - The vertices, then fewer and fewer of them.
/// * `ways` - Where the squares go at each level.
/// * `size` - The side of a square.
fn places(levels: &[Level], ways: &[Vec<Vec3>], size: f32) -> Vec<Vec3> {
    let mut places: Vec<Vec3> = Vec::new();
    for (level, ways) in levels.iter().zip(ways).rev() {
        places = match level.above.is_empty() {
            true => level.nodes.iter().map(|node| node.place).collect(),
            false => level.above.iter().map(|it| places[*it as usize]).collect(),
        };
        for index in (0..TIMES).flat_map(|_| 0..level.nodes.len()) {
            places[index] = level.place(index, ways, &places, size);
        }
    }
    places
}
