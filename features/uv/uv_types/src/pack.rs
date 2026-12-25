use crate::islands::{fold, is_same_fold, islands_in_map};
use edit_mesh_types::{EditMesh, Topology};
use glam::Vec2;

/// How many columns the image has to compare the shapes of islands.
const COLUMNS: usize = 256;
/// Texture coordinates further than this are not taken seriously.
const FARTHEST: f32 = 1e6;
/// How many sizes are tried.
const TRIES: usize = 12;

/// How islands are arranged in an image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packing {
    /// Free space around each island, as a part of the side of the image.
    pub margin: f32,
    /// Whether islands can be turned to take less place.
    pub turns: bool,
}

impl Default for Packing {
    fn default() -> Self {
        Self {
            margin: 0.005,
            turns: true,
        }
    }
}

/// What to do to an island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Where the horizontal axis goes, with a length of 1.
    pub turn: Vec2,
    /// It is the same for all islands.
    pub scale: f32,
    /// Added last.
    pub offset: Vec2,
}

impl Placement {
    pub fn apply(&self, uv: Vec2) -> Vec2 {
        self.turn.rotate(uv) * self.scale + self.offset
    }
}

/// An island turned in a way, seen as the space that it takes in each column.
struct Shape {
    turn: Vec2,
    size: Vec2,
    /// Of the turned island.
    min: Vec2,
    sides: Vec<[Vec2; 2]>,
}

/// The first and last row of a shape in each column.
struct Outline(Vec<[f32; 2]>);

/// Where an island goes, before everything gets its final scale.
#[derive(Clone, Copy)]
struct Spot {
    shape: usize,
    corner: Vec2,
}

/// Finds how to arrange islands in the image, as large as possible. Each one is given by the
/// sides of its border.
pub fn pack(islands: &[Vec<[Vec2; 2]>], packing: &Packing) -> Vec<Placement> {
    let shapes: Vec<_> = islands.iter().map(|it| shapes(it, packing.turns)).collect();
    let height = |island: &usize| shapes[*island][0].size.y;
    let mut order: Vec<_> = (0..islands.len()).collect();
    order.sort_by(|a, b| height(b).total_cmp(&height(a)));
    let areas = shapes.iter().map(|shapes| shapes[0].size.element_product());
    let area: f32 = areas.sum();
    let longest = shapes.iter().map(|shapes| shapes[0].size.min_element());
    let longest = longest.fold(0.0, f32::max);
    // The side of the square is between these two.
    let mut low = longest.max(area.sqrt() * 0.4);
    if low <= 0.0 {
        return vec![Placement::still(); islands.len()];
    }
    let margin = packing.margin.clamp(0.0, 0.2);
    let place = |side: f32| arrange(&shapes, &order, side, margin * side);
    let mut high = low;
    let mut best = place(high);
    while best.is_none() {
        low = high;
        high *= 1.3;
        // Margins alone can take the whole image when there are too many islands.
        if high > low.max(1.0) * 1e12 {
            return vec![Placement::still(); islands.len()];
        }
        best = place(high);
        if best.is_none() && margin * margin * islands.len() as f32 > 0.2 {
            return pack(
                islands,
                &Packing {
                    margin: margin / 2.0,
                    ..*packing
                },
            );
        }
    }
    for _ in 0..TRIES {
        let middle = (low + high) / 2.0;
        match place(middle) {
            Some(found) => (high, best) = (middle, Some(found)),
            None => low = middle,
        }
    }
    let spots = best.unwrap_or_default();
    let placements = spots.iter().zip(&shapes).map(|(spot, shapes)| {
        let shape = &shapes[spot.shape];
        Placement {
            turn: shape.turn,
            scale: 1.0 / high,
            offset: (spot.corner - shape.min) / high,
        }
    });
    placements.collect()
}

impl Placement {
    fn still() -> Self {
        Self {
            turn: Vec2::X,
            scale: 1.0,
            offset: Vec2::ZERO,
        }
    }
}

/// Arranges the islands that these faces make in a map.
pub fn pack_map(
    mesh: &EditMesh,
    topology: &Topology,
    uvs: &mut [Vec2],
    faces: &[u32],
    packing: &Packing,
) {
    for corner in faces.iter().flat_map(|face| mesh.face(*face).indices()) {
        let uv = &mut uvs[corner as usize];
        *uv = match uv.is_finite() {
            true => uv.clamp(Vec2::splat(-FARTHEST), Vec2::splat(FARTHEST)),
            false => Vec2::ZERO,
        };
    }
    let islands = islands_in_map(mesh, topology, uvs, faces);
    let borders = islands.iter().map(|faces| {
        let corners = faces.iter().flat_map(|face| mesh.face(*face).indices());
        let corners = corners.filter(|corner| {
            let fold = fold(mesh, topology, mesh.corner_edge(*corner));
            !fold.is_some_and(|fold| is_same_fold(uvs, &fold))
        });
        let sides = corners.map(|corner| [corner, topology.next(corner)]);
        let sides = sides.map(|side| side.map(|corner| uvs[corner as usize]));
        sides.collect()
    });
    let borders: Vec<_> = borders.collect();
    for (faces, placement) in islands.iter().zip(pack(&borders, packing)) {
        for corner in faces.iter().flat_map(|face| mesh.face(*face).indices()) {
            let uv = &mut uvs[corner as usize];
            *uv = placement.apply(*uv);
        }
    }
}

/// The ways to turn an island. The first one is the most compact, and lies on its side only if
/// it is not allowed to turn.
fn shapes(sides: &[[Vec2; 2]], turns: bool) -> Vec<Shape> {
    let points: Vec<_> = sides.iter().flatten().copied().collect();
    if !turns {
        return vec![Shape::new(sides, Vec2::X)];
    }
    let turn = compact_turn(&points);
    let quarters = [turn, turn.perp(), -turn, -turn.perp()];
    let mut shapes = quarters.map(|turn| Shape::new(sides, turn));
    // Those that are wide make lower rows.
    if shapes[0].size.y > shapes[0].size.x {
        shapes.swap(0, 1);
    }
    shapes.into()
}

impl Shape {
    fn new(sides: &[[Vec2; 2]], turn: Vec2) -> Self {
        let sides = sides.iter();
        let sides = sides.map(|it| it.map(|point| turn.rotate(point)));
        let sides: Vec<_> = sides.collect();
        let points = sides.iter().flatten();
        let [min, max] = points.fold([Vec2::INFINITY, Vec2::NEG_INFINITY], |[min, max], it| {
            [min.min(*it), max.max(*it)]
        });
        let is_empty = sides.is_empty();
        Self {
            turn,
            size: if is_empty { Vec2::ZERO } else { max - min },
            min: if is_empty { Vec2::ZERO } else { min },
            sides,
        }
    }

    /// With free space around it. `None` if it is wider than the image.
    fn outline(&self, column: f32, margin: f32) -> Option<Outline> {
        let count = ((self.size.x + 2.0 * margin) / column).ceil().max(1.0) as usize;
        if count > COLUMNS {
            return None;
        }
        let mut rows = vec![[f32::INFINITY, f32::NEG_INFINITY]; count];
        for side in &self.sides {
            let [from, to] = side.map(|point| point - self.min + margin);
            let (from, to) = if from.x < to.x {
                (from, to)
            } else {
                (to, from)
            };
            // The columns that the margin reaches count too.
            let first = ((from.x - margin) / column).floor().max(0.0) as usize;
            let last = ((to.x + margin) / column).floor() as usize;
            let reached = rows.iter_mut().enumerate().take(last + 1).skip(first);
            for (index, row) in reached {
                let left = index as f32 * column - margin;
                let ends = [left, left + column + 2.0 * margin].map(|x| {
                    let part = (x - from.x) / (to.x - from.x).max(f32::MIN_POSITIVE);
                    from.y + (to.y - from.y) * part.clamp(0.0, 1.0)
                });
                // A side that is upright is in a single column.
                let is_upright = to.x - from.x <= f32::MIN_POSITIVE;
                let ends = if is_upright { [from.y, to.y] } else { ends };
                row[0] = row[0].min(ends[0].min(ends[1]) - margin);
                row[1] = row[1].max(ends[0].max(ends[1]) + margin);
            }
        }
        Some(Outline(rows))
    }
}

/// Puts each island as high as it can go in a square, those before it staying in place. `None`
/// if they do not fit.
fn arrange(shapes: &[Vec<Shape>], order: &[usize], side: f32, margin: f32) -> Option<Vec<Spot>> {
    let column = side / COLUMNS as f32;
    let mut filled = [0.0_f32; COLUMNS];
    let none = Spot {
        shape: 0,
        corner: Vec2::ZERO,
    };
    let mut spots = vec![none; shapes.len()];
    for island in order {
        let mut best: Option<(f32, usize, usize, f32)> = None;
        let mut outlines = Vec::with_capacity(shapes[*island].len());
        for (index, shape) in shapes[*island].iter().enumerate() {
            let Some(outline) = shape.outline(column, margin) else {
                outlines.push(Outline(Vec::new()));
                continue;
            };
            let count = outline.0.len();
            for first in 0..=COLUMNS - count {
                let columns = filled[first..].iter().zip(&outline.0);
                let row = columns.map(|(filled, row)| filled - row[0]);
                let row = row.fold(0.0, f32::max);
                let bottom = row + shape.size.y + 2.0 * margin;
                let is_better = best.as_ref().is_none_or(|best| bottom < best.0);
                if bottom <= side && is_better {
                    best = Some((bottom, index, first, row));
                }
            }
            outlines.push(outline);
        }
        let (_, shape, first, row) = best?;
        for (filled, rows) in filled[first..].iter_mut().zip(&outlines[shape].0) {
            *filled = filled.max(row + rows[1]);
        }
        let corner = Vec2::new(first as f32 * column, row) + margin;
        spots[*island] = Spot { shape, corner };
    }
    Some(spots)
}

/// How to turn points for them to be in the smallest box. One of its sides always lies on the
/// outline of the points.
fn compact_turn(points: &[Vec2]) -> Vec2 {
    let outline = outline(points);
    let nexts = outline.iter().cycle().skip(1);
    let turns = outline.iter().zip(nexts).filter_map(|(a, b)| {
        let along = (*b - *a).try_normalize()?;
        let turn = Vec2::new(along.x, -along.y);
        let start = [Vec2::INFINITY, Vec2::NEG_INFINITY];
        let [min, max] = outline.iter().fold(start, |[min, max], point| {
            let point = turn.rotate(*point);
            [min.min(point), max.max(point)]
        });
        Some((turn, (max - min).element_product()))
    });
    let best = turns.min_by(|a, b| a.1.total_cmp(&b.1));
    best.map_or(Vec2::X, |(turn, _)| nearest_quarter(turn))
}

/// The same box, turned as little as possible.
fn nearest_quarter(turn: Vec2) -> Vec2 {
    let quarters = [turn, turn.perp(), -turn, -turn.perp()];
    let best = quarters.into_iter().max_by(|a, b| a.x.total_cmp(&b.x));
    best.unwrap_or(turn)
}

/// The smallest polygon without hollows around points.
fn outline(points: &[Vec2]) -> Vec<Vec2> {
    let mut points = points.to_vec();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut kept: Vec<Vec2> = Vec::new();
        for point in points {
            while let [.., a, b] = kept[..] {
                if (b - a).perp_dot(point - a) > 0.0 {
                    break;
                }
                kept.pop();
            }
            kept.push(point);
        }
        kept.pop();
        kept
    };
    let mut outline = half(&mut points.iter().copied());
    outline.extend(half(&mut points.iter().rev().copied()));
    outline
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(width: f32, height: f32, turn: f32) -> Vec<[Vec2; 2]> {
        let corners = [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
        let turn = Vec2::from_angle(turn);
        let [a, b, c, d] = corners.map(|corner| turn.rotate(corner.into()) + 7.0);
        vec![[a, b], [b, c], [c, d], [d, a]]
    }

    /// The box around each island once it is placed.
    fn boxes(islands: &[Vec<[Vec2; 2]>], packing: &Packing) -> Vec<[Vec2; 2]> {
        let placements = pack(islands, packing);
        let boxes = islands.iter().zip(placements).map(|(island, placement)| {
            let points = island.iter().flatten().map(|it| placement.apply(*it));
            points.fold([Vec2::INFINITY, Vec2::NEG_INFINITY], |[min, max], it| {
                [min.min(it), max.max(it)]
            })
        });
        boxes.collect()
    }

    fn gap([low, high]: [Vec2; 2], [other_low, other_high]: [Vec2; 2]) -> f32 {
        (other_low - high).max(low - other_high).max_element()
    }

    #[test]
    fn islands_are_apart_and_fill_the_image() {
        let islands: Vec<_> = (0..40)
            .map(|index| rectangle(1.0 + (index % 7) as f32, 1.0 + (index % 3) as f32, 0.0))
            .collect();
        for margin in [0.0, 0.01] {
            for turns in [false, true] {
                let packing = Packing { margin, turns };
                let boxes = boxes(&islands, &packing);
                let mut used = 0.0;
                for (index, one) in boxes.iter().enumerate() {
                    assert!(one[0].min_element() >= margin - 1e-4, "{one:?}");
                    assert!(one[1].max_element() <= 1.0 - margin + 1e-4, "{one:?}");
                    used += (one[1] - one[0]).element_product();
                    for other in &boxes[index + 1..] {
                        assert!(gap(*one, *other) >= margin - 1e-4, "{one:?} {other:?}");
                    }
                }
                assert!(used > if margin > 0.0 { 0.6 } else { 0.8 }, "{used}");
            }
        }
    }

    #[test]
    fn an_island_is_turned_straight() {
        let boxes = boxes(&[rectangle(2.0, 2.0, 0.4)], &Packing::default());
        let size = boxes[0][1] - boxes[0][0];
        assert!(size.min_element() > 0.97, "{size}");
    }

    #[test]
    fn nothing_and_points_can_be_packed() {
        assert!(pack(&[], &Packing::default()).is_empty());
        let points = vec![vec![[Vec2::ONE; 2]], vec![]];
        let placements = pack(&points, &Packing::default());
        assert!(placements.iter().all(|it| it.scale.is_finite()));
        // Margins that do not fit are made smaller.
        let many = vec![rectangle(1.0, 1.0, 0.0); 400];
        let packing = Packing {
            margin: 0.1,
            turns: false,
        };
        assert!(pack(&many, &packing)[0].scale > 0.01);
    }
}
