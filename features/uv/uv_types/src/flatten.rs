use crate::Chart;
use crate::solver::System;
use glam::{DVec2, DVec3, Vec2};
use std::collections::BTreeMap;

/// Points of a chart that stay where the user put them.
pub type Pins = BTreeMap<u32, Vec2>;

/// How many times [`even`] improves its result.
const STEPS: usize = 12;

/// A triangle of the surface, laid flat by itself.
struct Flat {
    points: [u32; 3],
    /// Its corners, the first one at the origin.
    corners: [DVec2; 3],
}

/// Lays a chart flat with the same angles as on the surface: squares stay squares, but may
/// become smaller. This is the method of the least squares conformal maps, by Levy and others.
///
/// The result has the size of the surface, or the one that pins give.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `pins` - The points that stay where they are, with their places in the image.
pub fn conformal(chart: &Chart, pins: &Pins) -> Vec<Vec2> {
    let flats = flats(chart);
    let is_free = pins.len() < 2;
    let held = match is_free {
        true => hold(chart),
        false => pins.iter().map(|(point, uv)| (*point, up(*uv))).collect(),
    };
    let places = solve_angles(chart, &flats, &held);
    finish(chart, places, pins, is_free)
}

/// Lays a chart flat with the same lengths as on the surface, as far as possible: the image is
/// as large everywhere. This is the method "as rigid as possible", by Liu and others.
/// One point always stays, since nothing else would tell where the others go.
///
/// A surface that is almost closed cannot keep its lengths: it would be folded. So the last result
/// where the fewest triangles are turned over counts.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `pins` - The points that stay where they are, with their places in the image.
pub fn even(chart: &Chart, pins: &Pins) -> Vec<Vec2> {
    let flats = flats(chart);
    let start = conformal(chart, pins);
    let mut places: Vec<_> = start.into_iter().map(up).collect();
    let is_free = pins.len() < 2;
    let held: BTreeMap<u32, DVec2> = match pins.is_empty() {
        true => places.first().map(|it| (0, *it)).into_iter().collect(),
        false => pins.iter().map(|(point, uv)| (*point, up(*uv))).collect(),
    };
    let unknowns = Unknowns::new(chart.positions.len(), &held);
    let mut entries = Vec::new();
    for flat in &flats {
        for (side, weight) in flat.weights().into_iter().enumerate() {
            let [from, to] = flat.side(side).map(|it| flat.points[it]);
            unknowns.link(&mut entries, from, to, weight);
        }
    }
    let system = System::new(unknowns.count, &entries);
    let mut best = (turned_over(&flats, &places), places.clone());
    for _ in 0..STEPS {
        let mut target = vec![DVec2::ZERO; unknowns.count];
        for flat in &flats {
            flat.pull(&places, &held, &unknowns, &mut target);
        }
        let [x, y] = [DVec2::X, DVec2::Y].map(|axis| {
            let target: Vec<_> = target.iter().map(|it| it.dot(axis)).collect();
            system.solve(&target)
        });
        for (row, point) in unknowns.points.iter().enumerate() {
            places[*point as usize] = DVec2::new(x[row], y[row]);
        }
        let turned = turned_over(&flats, &places);
        if turned <= best.0 {
            best = (turned, places.clone());
        }
    }
    finish(chart, best.1, pins, is_free)
}

/// How many triangles are seen from behind in the image.
///
/// # Arguments
///
/// * `flats` - The triangles.
/// * `places` - Where the points are, with an axis that goes up.
fn turned_over(flats: &[Flat], places: &[DVec2]) -> usize {
    let is_turned = |flat: &&Flat| {
        let [a, b, c] = flat.points.map(|point| places[point as usize]);
        (b - a).perp_dot(c - a) < 0.0
    };
    flats.iter().filter(is_turned).count()
}

/// Points that are to be found.
struct Unknowns {
    count: usize,
    points: Vec<u32>,
    /// `u32::MAX` for those that are known.
    rows: Vec<u32>,
}

impl Unknowns {
    /// Gives a row to each point that can move.
    ///
    /// # Arguments
    ///
    /// * `points` - How many points there are.
    /// * `held` - Those that stay, with their places.
    fn new(points: usize, held: &BTreeMap<u32, DVec2>) -> Self {
        let free = (0..points as u32).filter(|point| !held.contains_key(point));
        let free: Vec<_> = free.collect();
        let mut rows = vec![u32::MAX; points];
        for (row, point) in free.iter().enumerate() {
            rows[*point as usize] = row as u32;
        }
        Self {
            count: free.len(),
            points: free,
            rows,
        }
    }

    /// The row of a point. `None` if it stays in place.
    ///
    /// # Arguments
    ///
    /// * `point` - Its number in the chart.
    fn row(&self, point: u32) -> Option<usize> {
        let row = self.rows[point as usize];
        (row != u32::MAX).then_some(row as usize)
    }

    /// Makes two points pull each other.
    ///
    /// # Arguments
    ///
    /// * `entries` - The matrix to add it to.
    /// * `from` - One of the points.
    /// * `to` - The other one.
    /// * `weight` - How strong it is.
    fn link(&self, entries: &mut Vec<(u32, u32, f64)>, from: u32, to: u32, weight: f64) {
        let rows = [from, to].map(|point| self.row(point).map(|row| row as u32));
        for row in rows.into_iter().flatten() {
            entries.push((row, row, weight));
        }
        if let [Some(from), Some(to)] = rows {
            entries.push((from, to, -weight));
            entries.push((to, from, -weight));
        }
    }
}

impl Flat {
    /// The corners at the ends of a side. It has the number of the corner in front of it.
    ///
    /// # Arguments
    ///
    /// * `side` - From 0 to 2.
    fn side(&self, side: usize) -> [usize; 2] {
        [(side + 1) % 3, (side + 2) % 3]
    }

    /// How much each side counts: the cotangent of the angle in front of it. Those of large
    /// angles are negative, and would let the search get lost.
    fn weights(&self) -> [f64; 3] {
        [0, 1, 2].map(|corner| {
            let [from, to] = self.side(corner);
            let from = self.corners[from] - self.corners[corner];
            let to = self.corners[to] - self.corners[corner];
            (from.dot(to) / from.perp_dot(to)).clamp(0.01, 100.0)
        })
    }

    /// Adds what the triangle asks for its points, for its sides to be as on the surface.
    ///
    /// # Arguments
    ///
    /// * `places` - Where the points are now in the image.
    /// * `held` - The points that stay, with their places.
    /// * `unknowns` - The others.
    /// * `target` - What the system has to give, for each unknown. It is changed.
    fn pull(
        &self,
        places: &[DVec2],
        held: &BTreeMap<u32, DVec2>,
        unknowns: &Unknowns,
        target: &mut [DVec2],
    ) {
        let turn = self.turn(places);
        for (side, weight) in self.weights().into_iter().enumerate() {
            let [from, to] = self.side(side);
            let along = turn.rotate(self.corners[to] - self.corners[from]) * weight;
            let [from, to] = [from, to].map(|it| self.points[it]);
            for (point, other, along) in [(from, to, -along), (to, from, along)] {
                if let Some(row) = unknowns.row(point) {
                    let known = held.get(&other).map_or(DVec2::ZERO, |it| *it * weight);
                    target[row] += along + known;
                }
            }
        }
    }

    /// How the triangle is turned in the image, as a direction of length 1.
    ///
    /// # Arguments
    ///
    /// * `places` - Where the points are in the image.
    fn turn(&self, places: &[DVec2]) -> DVec2 {
        let weights = self.weights();
        let turns = [0, 1, 2].map(|side| {
            let [from, to] = self.side(side);
            let before = self.corners[to] - self.corners[from];
            let [from, to] = [from, to].map(|it| places[self.points[it] as usize]);
            let after = to - from;
            DVec2::new(before.dot(after), before.perp_dot(after)) * weights[side]
        });
        turns.into_iter().sum::<DVec2>().normalize_or(DVec2::X)
    }
}

/// A triangle at least this thin, as a part of its longest side.
const THIN: f64 = 0.01;

/// Triangles without a surface get a small one, for what is behind them to stay linked.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
fn flats(chart: &Chart) -> Vec<Flat> {
    let count = chart.triangles.len().max(1) as f32;
    let usual = f64::from((chart.area() / count).sqrt());
    let flats = chart.triangles.iter().map(|points| {
        let [a, b, c] = points.map(|point| place(chart, point));
        let longest = [b - a, c - b, a - c].map(DVec3::length);
        let longest = longest.into_iter().fold(usual * THIN, f64::max);
        let thinnest = longest.max(f64::from(f32::MIN_POSITIVE)) * THIN;
        let along = (b - a).normalize_or_zero();
        let across = c - a;
        let height = match along == DVec3::ZERO {
            true => across.length(),
            false => across.cross(along).length(),
        };
        let corners = [
            DVec2::ZERO,
            DVec2::new((b - a).length().max(thinnest), 0.0),
            DVec2::new(across.dot(along), height.max(thinnest)),
        ];
        Flat {
            points: *points,
            corners,
        }
    });
    flats.collect()
}

/// Where a point is on the surface.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `point` - Its number in the chart.
fn place(chart: &Chart, point: u32) -> DVec3 {
    chart.positions[point as usize].as_dvec3()
}

/// Images go down, and the surface is easier to turn with an axis that goes up.
///
/// # Arguments
///
/// * `uv` - Texture coordinates.
fn up(uv: Vec2) -> DVec2 {
    DVec2::new(f64::from(uv.x), -f64::from(uv.y))
}

/// Two points far from each other, at the distance that they have on the surface.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
fn hold(chart: &Chart) -> BTreeMap<u32, DVec2> {
    let mut points = chart.border();
    if points.is_empty() {
        points = (0..chart.positions.len() as u32).collect();
    }
    let farthest = |from: u32| {
        let from = place(chart, from);
        let distance = |point: &u32| from.distance_squared(place(chart, *point));
        let ordered = points.iter().copied();
        ordered.max_by(|a, b| distance(a).total_cmp(&distance(b)))
    };
    let first = points.first().and_then(|point| farthest(*point));
    let ends = first.and_then(|first| Some((first, farthest(first)?)));
    let Some((first, last)) = ends.filter(|(first, last)| first != last) else {
        return BTreeMap::new();
    };
    let length = place(chart, first).distance(place(chart, last));
    [(first, DVec2::ZERO), (last, DVec2::new(length, 0.0))].into()
}

/// Each triangle asks that its third corner is where the two others say. The sum of the squares
/// of what is missing is as small as possible.
/// The two coordinates of a point follow each other among the unknowns. For a triangle that keeps
/// its angles, the sum of the products of its factors with its places, as complex numbers, is 0.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `flats` - Its triangles, laid flat one by one.
/// * `held` - The points that stay, with their places.
fn solve_angles(chart: &Chart, flats: &[Flat], held: &BTreeMap<u32, DVec2>) -> Vec<DVec2> {
    let unknowns = Unknowns::new(chart.positions.len(), held);
    let count = unknowns.count * 2;
    let mut entries = Vec::new();
    let mut target = vec![0.0; count];
    for flat in flats {
        let [a, b, c] = flat.corners;
        let size = (b - a).perp_dot(c - a).sqrt();
        let factors = [(c - b) / size, (a - c) / size, (b - a) / size];
        for (one, factor) in flat.points.iter().zip(factors) {
            let Some(row) = unknowns.row(*one) else {
                continue;
            };
            for (other, by) in flat.points.iter().zip(factors) {
                let same = factor.dot(by);
                let turned = factor.perp_dot(by);
                let Some(column) = unknowns.row(*other) else {
                    let known = DVec2::new(same, turned).rotate(held[other]);
                    target[row * 2] -= known.x;
                    target[row * 2 + 1] -= known.y;
                    continue;
                };
                let (row, column) = (row as u32 * 2, column as u32 * 2);
                entries.push((row, column, same));
                entries.push((row + 1, column + 1, same));
                entries.push((row, column + 1, -turned));
                entries.push((row + 1, column, turned));
            }
        }
    }
    let found = System::new(count, &entries).solve(&target);
    let mut places = vec![DVec2::ZERO; chart.positions.len()];
    for (point, place) in held {
        places[*point as usize] = *place;
    }
    for (row, point) in unknowns.points.iter().enumerate() {
        places[*point as usize] = DVec2::new(found[row * 2], found[row * 2 + 1]);
    }
    places
}

/// Goes back to coordinates of the image, with the size of the surface if nothing else tells
/// it, and where the only pin is.
/// A surface that goes through itself may have no better answer than being seen from a side.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `places` - Where the points are, with an axis that goes up.
/// * `pins` - The points that stay where they are, with their places in the image.
/// * `is_free` - Whether nothing gives the size.
fn finish(chart: &Chart, mut places: Vec<DVec2>, pins: &Pins, is_free: bool) -> Vec<Vec2> {
    if is_free {
        let areas = chart.triangles.iter().map(|triangle| {
            let [a, b, c] = triangle.map(|point| places[point as usize]);
            (b - a).perp_dot(c - a).abs() / 2.0
        });
        let area: f64 = areas.sum();
        let scale = (f64::from(chart.area()) / area).sqrt();
        let scale = if scale.is_finite() { scale } else { 1.0 };
        places.iter_mut().for_each(|place| *place *= scale);
    }
    if !is_reasonable(chart, &places, pins) {
        places = seen_from_front(chart);
    }
    if let Some((point, uv)) = pins.iter().next().filter(|_| is_free) {
        let away = up(*uv) - places[*point as usize];
        places.iter_mut().for_each(|place| *place += away);
    }
    let places = places.into_iter();
    places
        .map(|it| Vec2::new(it.x as f32, -it.y as f32))
        .collect()
}

/// Whether nothing is further than going along all the sides of the surface, or than many times
/// the distance between the pins.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
/// * `places` - Where the points are, with an axis that goes up.
/// * `pins` - The points that stay where they are, with their places in the image.
fn is_reasonable(chart: &Chart, places: &[DVec2], pins: &Pins) -> bool {
    let sides = chart
        .triangles
        .iter()
        .flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]]);
    let length = sides.map(|ends| {
        let [from, to] = ends.map(|point| place(chart, *point));
        from.distance(to)
    });
    let length: f64 = length.sum();
    let size = |places: &mut dyn Iterator<Item = DVec2>| {
        let start = [DVec2::INFINITY, DVec2::NEG_INFINITY];
        let [low, high] = places.fold(start, |[low, high], it| [low.min(it), high.max(it)]);
        (high - low).max_element()
    };
    let most = match pins.len() {
        0 | 1 => length,
        _ => size(&mut pins.values().map(|uv| up(*uv))).max(1e-3) * 1e4,
    };
    let is_finite = places.iter().all(|place| place.is_finite());
    is_finite && size(&mut places.iter().copied()) <= most
}

/// The surface as someone in front of most of it sees it.
///
/// # Arguments
///
/// * `chart` - A surface in one piece, as it is cut.
fn seen_from_front(chart: &Chart) -> Vec<DVec2> {
    let normals = chart.triangles.iter().map(|triangle| {
        let [a, b, c] = triangle.map(|point| place(chart, point));
        (b - a).cross(c - a)
    });
    let normal = normals.sum::<DVec3>().normalize_or(DVec3::Z);
    let (right, above) = normal.any_orthonormal_pair();
    let points = 0..chart.positions.len() as u32;
    let points = points.map(|point| place(chart, point));
    points
        .map(|it| DVec2::new(it.dot(right), it.dot(above)))
        .collect()
}
