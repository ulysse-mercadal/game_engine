use glam::{Affine3A, DVec2, DVec3, Mat4, Vec3, Vec4};
use render_api::Viewpoint;
use scene_render_types::{Occluder, Sphere};

/// How many rows of samples there are at least, if the image has enough pixels.
const ROWS: u32 = 540;
/// How many samples there are along a side of a tile.
const TILE: usize = 8;

/// A rectangle of samples, and the closest thing in it.
struct Area {
    /// The first and the last one.
    columns: [usize; 2],
    /// The first and the last one.
    rows: [usize; 2],
    depth: f32,
}

/// How far the closest surfaces are, at samples that are a few pixels apart. As on the card, closer is greater, and
/// 0 is nothing.
///
/// What is between samples is not known: an object that is only seen through a hole smaller than that is lost.
pub struct Depths {
    /// From the world to the eye, then to the image.
    to_eye: Mat4,
    lens: Mat4,
    /// How many samples there are for the whole image, which can end between two of them.
    size: [f32; 2],
    columns: usize,
    rows: usize,
    samples: Vec<f32>,
    /// The furthest sample of each tile, once everything is drawn.
    tiles: Vec<f32>,
}

impl Depths {
    /// Nothing is drawn yet.
    ///
    /// # Arguments
    ///
    /// * `eye` - Where the scene is seen from.
    /// * `size` - Of the image, in pixels.
    pub fn new(eye: &Viewpoint, size: [u32; 2]) -> Self {
        let [width, height] = size.map(|side| side.max(1));
        let step = (height / ROWS).max(2) as f32;
        let from_origin = Viewpoint {
            place: Affine3A::IDENTITY,
            ..*eye
        };
        let size = [width as f32 / step, height as f32 / step];
        let [columns, rows] = size.map(|side| side.ceil() as usize + 1);
        let tiles = columns.div_ceil(TILE) * rows.div_ceil(TILE);
        Self {
            to_eye: eye.to_eye(),
            lens: from_origin.projection(width as f32 / height as f32),
            size,
            columns,
            rows,
            samples: vec![0.0; columns * rows],
            tiles: vec![0.0; tiles],
        }
    }

    /// Draws an object.
    ///
    /// # Arguments
    ///
    /// * `shape` - Its shape.
    /// * `place` - From the shape to the world.
    /// * `is_mirrored` - Whether its triangles are inside out.
    /// * `is_double` - Whether both of their sides are drawn.
    pub fn draw(&mut self, shape: &Occluder, place: Mat4, (is_mirrored, is_double): (bool, bool)) {
        let to_image = self.lens * self.to_eye * place;
        let corners = shape.positions.iter();
        let corners: Vec<_> = corners.map(|it| to_image * it.extend(1.0)).collect();
        for triangle in &shape.triangles {
            let [a, b, c] = triangle.map(|index| corners[index as usize]);
            let front = if is_mirrored { [a, c, b] } else { [a, b, c] };
            let (polygon, count) = cut(front);
            let polygon = polygon.map(|corner| self.sample(corner));
            for index in 2..count {
                let triangle = [polygon[0], polygon[index - 1], polygon[index]];
                self.fill(triangle);
                if is_double {
                    let [a, b, c] = triangle;
                    self.fill([a, c, b]);
                }
            }
        }
    }

    /// Prepares the tiles, once everything is drawn, to answer faster.
    pub fn finish(&mut self) {
        let across = self.columns.div_ceil(TILE);
        self.tiles.fill(f32::INFINITY);
        for (row, samples) in self.samples.chunks_exact(self.columns).enumerate() {
            let tiles = &mut self.tiles[row / TILE * across..][..across];
            for (tile, samples) in tiles.iter_mut().zip(samples.chunks(TILE)) {
                *tile = samples.iter().fold(*tile, |a, b| a.min(*b));
            }
        }
    }

    /// Whether what was drawn is in front of a whole sphere.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    pub fn hides(&self, sphere: Sphere) -> bool {
        self.around(sphere)
            .is_some_and(|area| self.is_covered(area))
    }

    /// Whether what was drawn is probably in front of a sphere. It only looks at a few samples.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    pub fn seems_to_hide(&self, sphere: Sphere) -> bool {
        self.around(sphere).is_some_and(|area| {
            let mut rows = (area.rows[0]..=area.rows[1]).step_by(TILE);
            rows.all(|row| {
                let samples = &self.samples[row * self.columns..];
                let samples = &samples[area.columns[0]..=area.columns[1]];
                let mut samples = samples.iter().step_by(TILE);
                samples.all(|sample| *sample > area.depth)
            })
        })
    }

    /// The part of the image where a sphere is. `None` if it is too close to the eye.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    fn around(&self, sphere: Sphere) -> Option<Area> {
        let center = self.to_eye.transform_point3(sphere.center);
        let radius = Vec3::splat(sphere.radius);
        let [far, near] = [center - radius, center + radius];
        let nearest = self.lens * Vec4::new(0.0, 0.0, near.z, 1.0);
        if !(nearest.w > 0.0 && nearest.z < nearest.w) {
            return None;
        }
        let corners = [near.z, far.z].map(|z| {
            let corner = |place: Vec3| self.sample(self.lens * place.with_z(z).extend(1.0));
            [corner(far), corner(near)]
        });
        let corners = corners.as_flattened();
        let low = corners.iter().fold(DVec3::INFINITY, |a, b| a.min(*b));
        let high = corners.iter().fold(DVec3::NEG_INFINITY, |a, b| a.max(*b));
        Some(Area {
            columns: outside([low.x, high.x], self.columns),
            rows: outside([low.y, high.y], self.rows),
            depth: nearest.z / nearest.w,
        })
    }

    /// Whether every sample of an area is closer than what is there.
    ///
    /// # Arguments
    ///
    /// * `area` - The area.
    fn is_covered(&self, area: Area) -> bool {
        let Area {
            columns,
            rows,
            depth,
        } = area;
        let across = self.columns.div_ceil(TILE);
        let tiles = rows[0] / TILE..=rows[1] / TILE;
        let mut tiles = tiles.flat_map(|row| {
            let tiles = columns[0] / TILE..=columns[1] / TILE;
            tiles.map(move |column| (row, column))
        });
        tiles.all(|(row, column)| {
            let part = |ends: [usize; 2], tile: usize| {
                ends[0].max(tile * TILE)..ends[1].min(tile * TILE + TILE - 1) + 1
            };
            let is_closer = |row: usize| {
                let samples = &self.samples[row * self.columns..][part(columns, column)];
                samples.iter().all(|sample| *sample > depth)
            };
            self.tiles[row * across + column] > depth || part(rows, row).all(is_closer)
        })
    }

    /// Where a corner is among the samples, and its depth.
    ///
    /// # Arguments
    ///
    /// * `corner` - On the image, as the card has it.
    fn sample(&self, corner: Vec4) -> DVec3 {
        let corner = corner.as_dvec4();
        let place = corner.truncate() / corner.w;
        let [width, height] = self.size.map(f64::from);
        DVec3::new(
            (place.x * 0.5 + 0.5) * width,
            (place.y * 0.5 + 0.5) * height,
            place.z,
        )
    }

    /// Draws a triangle, if its front is seen. One that is thinner than the space between two samples could seem to
    /// cover what is next to it, so it is left out.
    ///
    /// # Arguments
    ///
    /// * `corners` - Where they are among the samples. They turn to the left if the front is seen.
    fn fill(&mut self, corners: [DVec3; 3]) {
        let [a, b, c] = corners;
        let flat = corners.map(DVec3::truncate);
        let sides = [flat[1] - flat[0], flat[2] - flat[1], flat[0] - flat[2]];
        let area = sides[0].perp_dot(sides[1]);
        let longest = sides.map(DVec2::length).into_iter().fold(0.0, f64::max);
        if !area.is_finite() || area <= longest {
            return;
        }
        let slopes = (b - a, c - a);
        let slope_x = (slopes.0.z * slopes.1.y - slopes.1.z * slopes.0.y) / area;
        let slope_y = (slopes.1.z * slopes.0.x - slopes.0.z * slopes.1.x) / area;
        let furthest = a.z.min(b.z).min(c.z) as f32;
        let closest = a.z.max(b.z).max(c.z) as f32;
        let low = flat[0].min(flat[1]).min(flat[2]).max(DVec2::ZERO);
        let high = flat[0].max(flat[1]).max(flat[2]);
        let last_row = high.y.min(self.rows as f64 - 1.0).floor();
        for row in low.y.ceil() as usize..(last_row + 1.0).max(0.0) as usize {
            let mut ends = [low.x, high.x.min(self.columns as f64 - 1.0)];
            for (corner, side) in flat.iter().zip(sides) {
                cross(*corner, side, row as f64, &mut ends);
            }
            let (start, end) = (ends[0].ceil(), ends[1].floor() + 1.0);
            if start >= end {
                continue;
            }
            let depth = a.z + (start - a.x) * slope_x + (row as f64 - a.y) * slope_y;
            let (depth, slope) = (depth as f32, slope_x as f32);
            let samples = &mut self.samples[row * self.columns..];
            for (index, sample) in samples[start as usize..end as usize].iter_mut().enumerate() {
                let depth = depth + index as i32 as f32 * slope;
                let depth = if depth < closest { depth } else { closest };
                let depth = if depth > furthest { depth } else { furthest };
                *sample = if *sample > depth { *sample } else { depth };
            }
        }
    }
}

/// Moves the ends of a row to where it crosses the side of a triangle.
///
/// # Arguments
///
/// * `corner` - A point of the side.
/// * `side` - Where it goes. The triangle is on its left.
/// * `row` - The row.
/// * `ends` - The ends of the row, in the triangle.
fn cross(corner: DVec2, side: DVec2, row: f64, ends: &mut [f64; 2]) {
    let up = row - corner.y;
    if side.y == 0.0 {
        if side.x * up < 0.0 {
            ends[1] = f64::NEG_INFINITY;
        }
        return;
    }
    let place = corner.x + side.x * up / side.y;
    if side.y > 0.0 {
        ends[1] = ends[1].min(place);
    } else {
        ends[0] = ends[0].max(place);
    }
}

/// The samples just outside a part of a row or a column.
///
/// # Arguments
///
/// * `ends` - Where it starts and ends.
/// * `count` - How many samples there are.
fn outside(ends: [f64; 2], count: usize) -> [usize; 2] {
    let last = count as f64 - 1.0;
    [ends[0].floor(), ends[1].ceil()].map(|end| end.clamp(0.0, last) as usize)
}

/// Leaves out the part of a triangle that is too close to the eye to be drawn. Gives the corners of the rest, and how
/// many there are.
///
/// # Arguments
///
/// * `corners` - On the image, as the card has them.
fn cut(corners: [Vec4; 3]) -> ([Vec4; 4], usize) {
    let mut rest = [corners[0]; 4];
    let mut count = 0;
    let mut add = |corner| {
        rest[count] = corner;
        count += 1;
    };
    let inside = |corner: Vec4| corner.w - corner.z;
    for index in 0..3 {
        let (from, to) = (corners[index], corners[(index + 1) % 3]);
        let (start, end) = (inside(from), inside(to));
        if start >= 0.0 {
            add(from);
        }
        if (start >= 0.0) != (end >= 0.0) {
            add(from.lerp(to, start / (start - end)));
        }
    }
    (rest, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use render_api::Lens;

    const SIZE: [u32; 2] = [641, 361];

    /// An eye at the origin, that looks towards -Z.
    ///
    /// # Arguments
    ///
    /// * `lens` - How it sees.
    fn eye(lens: Lens) -> Viewpoint {
        Viewpoint {
            place: Affine3A::IDENTITY,
            lens,
            near: 0.1,
        }
    }

    /// How the tests see.
    fn eyes() -> [Viewpoint; 2] {
        let perspective = Lens::Perspective { field_of_view: 1.0 };
        let plan = Lens::Orthographic {
            height: 10.0,
            far: 100.0,
        };
        [perspective, plan].map(eye)
    }

    /// A square of 2 x 2, seen from +Z.
    fn square() -> Occluder {
        let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        Occluder {
            positions: corners.map(|[x, y]| Vec3::new(x, y, 0.0)).to_vec(),
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            error: 0.0,
        }
    }

    /// What squares hide.
    ///
    /// # Arguments
    ///
    /// * `eye` - Where they are seen from.
    /// * `places` - Where they are.
    /// * `sides` - See [`Depths::draw`].
    fn squares(eye: &Viewpoint, places: &[Mat4], sides: (bool, bool)) -> Depths {
        let mut depths = Depths::new(eye, SIZE);
        for place in places {
            depths.draw(&square(), *place, sides);
        }
        depths.finish();
        depths
    }

    /// Whether a sphere is hidden.
    ///
    /// # Arguments
    ///
    /// * `depths` - What hides it.
    /// * `center` - Where it is.
    /// * `radius` - Its size.
    fn hides(depths: &Depths, center: [f32; 3], radius: f32) -> bool {
        let center = center.into();
        depths.hides(Sphere { center, radius })
    }

    #[test]
    fn only_what_is_behind_is_hidden() {
        for eye in eyes() {
            let depths = squares(
                &eye,
                &[Mat4::from_translation(Vec3::NEG_Z * 5.0)],
                (false, false),
            );
            for (center, radius, is_hidden) in [
                ([0.0, 0.0, -8.0], 0.5, true),
                ([0.0, 0.0, -5.6], 0.5, true),
                ([0.0, 0.0, -5.4], 0.5, false),
                ([0.0, 0.0, -3.0], 0.5, false),
                ([0.3, 0.3, -5.6], 0.5, true),
                ([0.0, 0.0, -20.0], 6.0, false),
                ([1.2, 0.0, -6.0], 0.1, false),
                ([0.0, 0.0, 5.0], 1.0, false),
                ([0.0, 0.0, 0.0], 50.0, false),
                ([f32::NAN; 3], 0.5, false),
            ] {
                let found = hides(&depths, center, radius);
                assert_eq!(found, is_hidden, "{center:?} {:?}", eye.lens);
            }
        }
    }

    #[test]
    fn the_back_of_a_surface_hides_nothing_unless_it_is_drawn() {
        let turned = Mat4::from_translation(Vec3::NEG_Z * 5.0) * Mat4::from_rotation_y(3.0);
        let mirrored =
            Mat4::from_translation(Vec3::NEG_Z * 5.0) * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        for eye in eyes() {
            for (place, sides, is_hidden) in [
                (turned, (false, false), false),
                (turned, (false, true), true),
                (mirrored, (true, false), true),
                (mirrored, (false, false), false),
            ] {
                let depths = squares(&eye, &[place], sides);
                assert_eq!(hides(&depths, [0.0, 0.0, -8.0], 0.3), is_hidden);
            }
        }
    }

    #[test]
    fn two_walls_hide_together_without_a_gap() {
        let wall = |x| Mat4::from_translation(Vec3::new(x, 0.0, -5.0));
        for eye in eyes() {
            let closed = squares(&eye, &[wall(-1.0), wall(1.0)], (false, false));
            assert!(hides(&closed, [0.0, 0.0, -8.0], 0.4));
            let open = squares(&eye, &[wall(-1.05), wall(1.05)], (false, false));
            assert!(!hides(&open, [0.0, 0.0, -8.0], 0.4));
        }
    }

    #[test]
    fn a_floor_under_the_eye_hides_what_is_below() {
        let flat = Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let floor =
            Mat4::from_translation(Vec3::NEG_Y) * Mat4::from_scale(Vec3::splat(500.0)) * flat;
        let depths = squares(&eyes()[0], &[floor], (false, false));
        assert!(hides(&depths, [0.0, -3.0, -6.0], 0.5));
        assert!(!hides(&depths, [0.0, -1.0, -6.0], 0.5));
        assert!(!hides(&depths, [0.0, 1.0, -6.0], 0.5));
    }

    #[test]
    fn thin_bars_hide_nothing() {
        let scale = Mat4::from_scale(Vec3::new(0.01, 5.0, 1.0));
        let bars = (0..200).map(|index| {
            let place = Vec3::new(index as f32 * 0.03 - 3.0, 0.0, -5.0);
            Mat4::from_translation(place) * scale
        });
        let depths = squares(&eyes()[1], &bars.collect::<Vec<_>>(), (false, false));
        assert!(!hides(&depths, [0.0, 0.0, -8.0], 0.4));
    }
}
