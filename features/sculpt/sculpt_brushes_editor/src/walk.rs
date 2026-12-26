use glam::Vec3;
use sculpt_types::SculptSurface;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Goes along the visible edges of a surface, from some vertices to all those that are not too far. Gives how long the
/// shortest way to each is.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `starts` - Where to start.
/// * `farthest` - How long a way can be.
pub fn walk(surface: &SculptSurface, starts: &[u32], farthest: f32) -> HashMap<u32, f32> {
    let mut reached = HashMap::new();
    let first = |vertex: &u32| Reverse((0_u32, *vertex));
    let mut queue: BinaryHeap<_> = starts.iter().map(first).collect();
    while let Some(Reverse((bits, vertex))) = queue.pop() {
        if reached.contains_key(&vertex) {
            continue;
        }
        let distance = f32::from_bits(bits);
        reached.insert(vertex, distance);
        let place = surface.position(vertex);
        for next in surface.visible_neighbors(vertex) {
            let distance = distance + surface.position(next).distance(place);
            if distance <= farthest && !reached.contains_key(&next) {
                queue.push(Reverse((distance.to_bits(), next)));
            }
        }
    }
    reached
}

/// The middle of a line of vertices, wherever they are close to each other. `None` if there is none.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `line` - The vertices.
/// * `next` - Gives those beside one of them.
pub fn middle_of<I: Iterator<Item = u32>>(
    surface: &SculptSurface,
    line: &[u32],
    next: impl Fn(u32) -> I,
) -> Option<Vec3> {
    let mut sum = Vec3::ZERO;
    let mut total = 0.0;
    for vertex in line {
        let place = surface.position(*vertex);
        let length: f32 = next(*vertex)
            .map(|other| surface.position(other).distance(place))
            .sum();
        sum += place * length;
        total += length;
    }
    match total > 0.0 {
        true => Some(sum / total),
        false => line.first().map(|vertex| surface.position(*vertex)),
    }
}
