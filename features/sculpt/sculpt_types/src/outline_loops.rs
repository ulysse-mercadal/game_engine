use crate::area::is_around;
use glam::Vec2;
use mesh_tools_types::simple_loops;

/// How close to the end of a segment another one goes through this end, as a part of its length.
const AT_END: f64 = 1e-6;

/// What is smaller has no area, as a part of the square of the size of the outline.
const NO_AREA: f32 = 1e-9;

/// A part of an outline that does not cross itself, nor the others.
pub struct SimpleLoop {
    pub points: Vec<Vec2>,
    /// How many of the others go around it.
    pub depth: usize,
}

/// Cuts an outline where it crosses itself. A place counts if it is in an odd number of these loops. The outer ones
/// come first.
///
/// # Arguments
///
/// * `outline` - The points, in order. The last one is joined to the first one.
pub fn loops_of(outline: &[Vec2]) -> Vec<SimpleLoop> {
    let (places, line) = with_crossings(outline);
    let size = outline.iter().map(|point| point.distance(outline[0]));
    let smallest = size.fold(0.0, f32::max).powi(2) * NO_AREA;
    let loops = simple_loops(line.into_iter().map(|point| (point, ()))).into_iter();
    let loops = loops.map(|line| {
        let points = line.iter().map(|(point, ())| places[*point as usize]);
        points.collect::<Vec<_>>()
    });
    let loops: Vec<_> = loops.filter(|it| area(it).abs() > smallest).collect();
    let depth = |own: usize| {
        let inside = (loops[own][0] + loops[own][1]) / 2.0;
        let others = (0..loops.len()).filter(|other| *other != own);
        others
            .filter(|other| is_around(&loops[*other], inside))
            .count()
    };
    let depths: Vec<_> = (0..loops.len()).map(depth).collect();
    let loops = loops.into_iter().zip(depths);
    let mut loops: Vec<_> = loops
        .map(|(points, depth)| SimpleLoop { points, depth })
        .collect();
    loops.sort_by_key(|it| it.depth);
    loops
}

/// The area in a loop, less than 0 if it turns clockwise.
///
/// # Arguments
///
/// * `points` - Its points.
pub fn area(points: &[Vec2]) -> f32 {
    let next = points.iter().cycle().skip(1);
    let sides = points.iter().zip(next);
    let sides = sides.map(|(a, b)| (*a - points[0]).perp_dot(*b - points[0]));
    sides.sum::<f32>() / 2.0
}

/// The places of an outline and of its crossings, and the numbers of those that it goes through, in order.
///
/// # Arguments
///
/// * `outline` - Its points.
fn with_crossings(outline: &[Vec2]) -> (Vec<Vec2>, Vec<u32>) {
    let mut places: Vec<Vec2> = Vec::with_capacity(outline.len());
    let mut own = Vec::with_capacity(outline.len());
    for point in outline {
        let known = places.iter().position(|it| it == point);
        own.push(known.unwrap_or(places.len()) as u32);
        if known.is_none() {
            places.push(*point);
        }
    }
    let ends: Vec<_> = (0..own.len())
        .map(|side| [own[side], own[(side + 1) % own.len()]])
        .collect();
    let segments: Vec<_> = ends
        .iter()
        .map(|ends| ends.map(|end| places[end as usize]))
        .collect();
    let mut along = vec![Vec::new(); own.len()];
    for (sides, parts) in crossings(&segments) {
        let at_end = [0, 1].map(|side| end_at(ends[sides[side]], parts[side]));
        let point = at_end[0].or(at_end[1]).unwrap_or(places.len() as u32);
        if point as usize == places.len() {
            let [start, end] = segments[sides[0]];
            places.push(start.lerp(end, parts[0] as f32));
        }
        for side in [0, 1].into_iter().filter(|side| at_end[*side].is_none()) {
            along[sides[side]].push((parts[side], point));
        }
    }
    let line = own.into_iter().zip(along).flat_map(|(start, mut along)| {
        along.sort_by(|a, b| a.0.total_cmp(&b.0));
        std::iter::once(start).chain(along.into_iter().map(|(_, point)| point))
    });
    let line = line.collect();
    (places, line)
}

/// The end of a segment that is at a place on it, if there is one.
///
/// # Arguments
///
/// * `ends` - The numbers of its ends.
/// * `part` - The place, from 0 to 1.
fn end_at(ends: [u32; 2], part: f64) -> Option<u32> {
    match part {
        ..AT_END => Some(ends[0]),
        _ if part > 1.0 - AT_END => Some(ends[1]),
        _ => None,
    }
}

/// The segments that cross, by pairs, with where they do along each one.
///
/// # Arguments
///
/// * `segments` - The ends of each one.
fn crossings(segments: &[[Vec2; 2]]) -> impl Iterator<Item = ([usize; 2], [f64; 2])> {
    let count = segments.len();
    let pairs = (0..count).flat_map(move |first| (first + 1..count).map(move |it| [first, it]));
    pairs.filter_map(|pair| Some((pair, crossing(pair.map(|side| segments[side]))?)))
}

/// Where two segments cross, from 0 to 1 along each one. `None` if they do not, or if they go the same way.
///
/// # Arguments
///
/// * `segments` - The ends of both.
fn crossing(segments: [[Vec2; 2]; 2]) -> Option<[f64; 2]> {
    let [[a, b], [c, d]] = segments.map(|ends| ends.map(Vec2::as_dvec2));
    let (first, second) = (b - a, d - c);
    let turn = first.perp_dot(second);
    let parts = [
        (c - a).perp_dot(second) / turn,
        (c - a).perp_dot(first) / turn,
    ];
    let is_on = |part: &f64| (0.0..=1.0).contains(part);
    (turn != 0.0 && parts.iter().all(is_on)).then_some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The area, in hundredths, and the depth of each loop of an outline.
    ///
    /// # Arguments
    ///
    /// * `points` - Its points.
    fn found(points: &[[f32; 2]]) -> Vec<(f32, usize)> {
        let points: Vec<_> = points.iter().copied().map(Vec2::from).collect();
        let loops = loops_of(&points).into_iter();
        loops
            .map(|it| ((area(&it.points) * 100.0).round().abs(), it.depth))
            .collect()
    }

    #[test]
    fn an_outline_is_cut_where_it_crosses_itself() {
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert_eq!(found(&square), [(400.0, 0)]);
        let eight = [[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]];
        assert_eq!(found(&eight), [(100.0, 0), (100.0, 0)]);
        let through_a_point = [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]];
        assert_eq!(found(&through_a_point), [(100.0, 0), (100.0, 0)]);
    }

    #[test]
    fn what_an_outline_goes_around_twice_is_deeper() {
        let twice = [
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 4.0],
            [1.0, 4.0],
            [1.0, 1.0],
            [3.0, 1.0],
            [3.0, 3.0],
            [0.0, 3.0],
        ];
        let loops = found(&twice);
        assert_eq!(loops.len(), 2);
        assert_eq!(loops[1], (400.0, 1));
    }

    #[test]
    fn a_line_that_comes_back_has_no_loop() {
        assert!(found(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]).is_empty());
        assert!(found(&[[1.0, 1.0]; 3]).is_empty());
    }
}
