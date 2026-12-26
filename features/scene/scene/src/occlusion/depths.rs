use super::tile::{SIDE, Tile, rectangle};
use glam::{Affine3A, DVec2, DVec3, Mat4, Vec3, Vec4};
use render_api::Viewpoint;
use scene_render_types::Sphere;

/// How many tiles the triangles can touch, which is about six images of 1920 x 1080.
const MOST_TILES: usize = 200_000;

/// A rectangle of pixels, and the closest thing in it.
struct Area {
    /// The first and the last one.
    columns: [usize; 2],
    /// The first and the last one.
    rows: [usize; 2],
    depth: f32,
}

/// How far the closest surfaces are at each pixel, or a bit further. As on the card, closer is greater, and 0 is
/// nothing. The card also draws what is in the middle of the pixels, so that both agree on what is hidden.
pub struct Depths {
    /// From the world to the eye, then to the image.
    to_eye: Mat4,
    lens: Mat4,
    /// Of the image, in pixels.
    size: [usize; 2],
    /// How many tiles there are along the width and along the height. The last ones can go out of the image.
    count: [usize; 2],
    tiles: Vec<Tile>,
    /// How many tiles the triangles touched.
    touched: usize,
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
        let from_origin = Viewpoint {
            place: Affine3A::IDENTITY,
            ..*eye
        };
        let size = [width, height].map(|side| side as usize);
        let count = size.map(|side| side.div_ceil(SIDE));
        Self {
            to_eye: eye.to_eye(),
            lens: from_origin.projection(width as f32 / height as f32),
            size,
            count,
            tiles: vec![Tile::default(); count[0] * count[1]],
            touched: 0,
        }
    }

    /// Whether what was drawn already took as long as it can in a frame.
    pub fn is_long(&self) -> bool {
        self.touched > MOST_TILES
    }

    /// Draws an object, or a part of it if that is [too long](Self::is_long).
    ///
    /// # Arguments
    ///
    /// * `positions` - The vertices of its shape.
    /// * `triangles` - Places of their corners in the positions.
    /// * `place` - From the shape to the world.
    /// * `is_mirrored` - Whether its triangles are inside out.
    /// * `is_double` - Whether both of their sides are drawn.
    pub fn draw(
        &mut self,
        (positions, triangles): (&[Vec3], &[[u32; 3]]),
        place: Mat4,
        (is_mirrored, is_double): (bool, bool),
    ) {
        let to_image = self.lens * self.to_eye * place;
        let corners = positions.iter();
        let corners: Vec<_> = corners.map(|it| to_image * it.extend(1.0)).collect();
        for triangle in triangles {
            if self.is_long() {
                return;
            }
            let [a, b, c] = triangle.map(|index| corners[index as usize]);
            let front = if is_mirrored { [a, c, b] } else { [a, b, c] };
            let (polygon, count) = cut(front);
            let polygon = polygon.map(|corner| self.pixel(corner));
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

    /// Whether what was drawn is in front of a whole sphere.
    ///
    /// # Arguments
    ///
    /// * `sphere` - In the world.
    pub fn hides(&self, sphere: Sphere) -> bool {
        let center = self.to_eye.transform_point3(sphere.center);
        let Some(depth) = self.nearest(center, sphere.radius) else {
            return false;
        };
        self.hides_point(center, depth)
            && self.is_covered(self.around(center, sphere.radius, depth))
    }

    /// The depth of the closest point of a sphere. `None` if it is too close to the eye.
    ///
    /// # Arguments
    ///
    /// * `center` - Seen from the eye.
    /// * `radius` - Its size.
    fn nearest(&self, center: Vec3, radius: f32) -> Option<f32> {
        let nearest = self.lens * Vec4::new(0.0, 0.0, center.z + radius, 1.0);
        (nearest.w > 0.0 && nearest.z < nearest.w).then(|| nearest.z / nearest.w)
    }

    /// Whether the pixel of a point has something closer than a depth. Most objects that are not hidden are found
    /// this way, which is much faster than looking at everything around them.
    ///
    /// # Arguments
    ///
    /// * `point` - Seen from the eye. It is in front of it.
    /// * `depth` - The depth.
    fn hides_point(&self, point: Vec3, depth: f32) -> bool {
        let place = self.lens * point.extend(1.0);
        let place = place.truncate() / place.w * 0.5 + 0.5;
        let pixel = |place: f32, count: usize| ((place * count as f32) as usize).min(count - 1);
        let (column, row) = (pixel(place.x, self.size[0]), pixel(place.y, self.size[1]));
        let tile = &self.tiles[row / SIDE * self.count[0] + column / SIDE];
        let [column, row] = [column, row].map(|it| [it % SIDE; 2]);
        tile.hides(depth, || rectangle(column, row))
    }

    /// The part of the image where a sphere is.
    ///
    /// # Arguments
    ///
    /// * `center` - Seen from the eye.
    /// * `radius` - Its size.
    /// * `depth` - Of its closest point.
    fn around(&self, center: Vec3, radius: f32, depth: f32) -> Area {
        let radius = Vec3::splat(radius);
        let [far, near] = [center - radius, center + radius];
        let corners = [near.z, far.z].map(|z| {
            let corner = |place: Vec3| self.pixel(self.lens * place.with_z(z).extend(1.0));
            [corner(far), corner(near)]
        });
        let corners = corners.as_flattened();
        let low = corners.iter().fold(DVec3::INFINITY, |a, b| a.min(*b));
        let high = corners.iter().fold(DVec3::NEG_INFINITY, |a, b| a.max(*b));
        Area {
            columns: outside([low.x, high.x], self.size[0]),
            rows: outside([low.y, high.y], self.size[1]),
            depth,
        }
    }

    /// Whether every pixel of an area has something closer than what is there.
    ///
    /// # Arguments
    ///
    /// * `area` - The area.
    fn is_covered(&self, area: Area) -> bool {
        let [columns, rows] = [area.columns, area.rows];
        let mut lines = rows[0] / SIDE..=rows[1] / SIDE;
        lines.all(|line| {
            let rows = part(rows, line);
            let tiles = &self.tiles[line * self.count[0]..];
            let mut tiles = (columns[0] / SIDE..=columns[1] / SIDE).map(|it| (it, &tiles[it]));
            tiles.all(|(column, tile)| {
                tile.hides(area.depth, || rectangle(part(columns, column), rows))
            })
        })
    }

    /// Where a corner is on the image, in pixels from the middle of the first one, and its depth.
    ///
    /// # Arguments
    ///
    /// * `corner` - On the image, as the card has it.
    fn pixel(&self, corner: Vec4) -> DVec3 {
        let corner = corner.as_dvec4();
        let place = corner.truncate() / corner.w;
        let [width, height] = self.size.map(|side| side as f64);
        DVec3::new(
            (place.x * 0.5 + 0.5) * width - 0.5,
            (place.y * 0.5 + 0.5) * height - 0.5,
            place.z,
        )
    }

    /// Draws a triangle, if its front is seen.
    ///
    /// # Arguments
    ///
    /// * `corners` - Where they are, in pixels. They turn to the left if the front is seen.
    fn fill(&mut self, corners: [DVec3; 3]) {
        let Some(plane) = Plane::new(corners) else {
            return;
        };
        let flat = corners.map(DVec3::truncate);
        let sides = [0, 1, 2].map(|index| Side::new(flat[index], flat[(index + 1) % 3]));
        let last = self.count.map(|count| (count * SIDE) as f64 - 1.0);
        let last = DVec2::from(last);
        let low = flat[0].min(flat[1]).min(flat[2]).max(DVec2::ZERO).ceil();
        let high = flat[0].max(flat[1]).max(flat[2]).min(last).floor();
        if low.x > high.x || low.y > high.y {
            return;
        }
        let rows = [low.y as usize, high.y as usize];
        for line in rows[0] / SIDE..=rows[1] / SIDE {
            let mut spans = [[0; 2]; SIDE];
            let [first, last] = part(rows, line);
            for (row, span) in spans.iter_mut().enumerate().take(last + 1).skip(first) {
                let mut ends = [low.x, high.x];
                let place = (line * SIDE + row) as f64;
                sides.iter().for_each(|side| side.cross(place, &mut ends));
                let [start, end] = [ends[0].ceil(), ends[1].floor() + 1.0];
                if start < end {
                    *span = [start as usize, end as usize];
                }
            }
            self.fill_line(line, &spans, &plane);
        }
    }

    /// Draws the part of a triangle that is in a line of tiles.
    ///
    /// # Arguments
    ///
    /// * `line` - The number of the line.
    /// * `spans` - Where the triangle starts and stops in each row of pixels.
    /// * `plane` - How far it is.
    fn fill_line(&mut self, line: usize, spans: &[[usize; 2]; SIDE], plane: &Plane) {
        let used = spans.iter().filter(|[start, end]| start < end);
        let start = used.clone().map(|span| span[0]).min();
        let Some((start, end)) = start.zip(used.map(|span| span[1]).max()) else {
            return;
        };
        let columns = start / SIDE..end.div_ceil(SIDE);
        self.touched += columns.len();
        let tiles = &mut self.tiles[line * self.count[0]..][columns.clone()];
        for (column, tile) in columns.zip(tiles) {
            tile.cover(spans, column * SIDE, plane.furthest(column, line));
        }
    }
}

/// The depth of a triangle.
struct Plane {
    /// In the middle of the first pixel.
    start: f64,
    /// How much it changes from a pixel to the next one, and from a row to the next one.
    slope: DVec2,
    /// Of the furthest corner.
    furthest: f64,
}

impl Plane {
    /// The plane of a triangle. `None` if its front is not seen.
    ///
    /// # Arguments
    ///
    /// * `corners` - Where they are, in pixels, and their depth.
    fn new(corners: [DVec3; 3]) -> Option<Self> {
        let [a, b, c] = corners;
        let (u, v) = (b - a, c - a);
        let area = u.x * v.y - u.y * v.x;
        if !area.is_finite() || area <= 0.0 {
            return None;
        }
        let slope = DVec2::new(u.z * v.y - v.z * u.y, v.z * u.x - u.z * v.x) / area;
        Some(Self {
            start: a.z - slope.dot(a.truncate()),
            slope,
            furthest: a.z.min(b.z).min(c.z),
        })
    }

    /// The depth of the furthest pixel of a tile.
    ///
    /// # Arguments
    ///
    /// * `column` - Of the tile.
    /// * `line` - Of the tile.
    fn furthest(&self, column: usize, line: usize) -> f32 {
        let first = DVec2::new((column * SIDE) as f64, (line * SIDE) as f64);
        let lost = self.slope.min(DVec2::ZERO) * (SIDE - 1) as f64;
        let depth = self.start + self.slope.dot(first) + lost.x + lost.y;
        depth.max(self.furthest) as f32
    }
}

/// A side of a triangle, which is on its left.
struct Side {
    start: DVec2,
    way: DVec2,
    /// How much it goes to the right from a row to the next one.
    slope: f64,
}

impl Side {
    /// The side between two corners.
    ///
    /// # Arguments
    ///
    /// * `start` - The first corner.
    /// * `end` - The next one.
    fn new(start: DVec2, end: DVec2) -> Self {
        let way = end - start;
        let slope = way.x / way.y;
        Self { start, way, slope }
    }

    /// Moves the ends of a row to where it crosses the side.
    ///
    /// # Arguments
    ///
    /// * `row` - The row.
    /// * `ends` - The ends of the row, in the triangle.
    fn cross(&self, row: f64, ends: &mut [f64; 2]) {
        let up = row - self.start.y;
        if self.way.y == 0.0 {
            if self.way.x * up < 0.0 {
                ends[1] = f64::NEG_INFINITY;
            }
            return;
        }
        let place = self.start.x + self.slope * up;
        if self.way.y > 0.0 {
            ends[1] = ends[1].min(place);
        } else {
            ends[0] = ends[0].max(place);
        }
    }
}

/// The part of a rectangle that is in a tile, in pixels from the start of the tile.
///
/// # Arguments
///
/// * `ends` - The first and the last pixels of the rectangle.
/// * `tile` - The number of the tile.
fn part(ends: [usize; 2], tile: usize) -> [usize; 2] {
    let start = tile * SIDE;
    [
        ends[0].max(start) - start,
        ends[1].min(start + SIDE - 1) - start,
    ]
}

/// The pixels just outside a part of a row or a column.
///
/// # Arguments
///
/// * `ends` - Where it starts and ends.
/// * `count` - How many pixels there are.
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

    /// What squares of 2 x 2 hide. They are seen from +Z.
    ///
    /// # Arguments
    ///
    /// * `eye` - Where they are seen from.
    /// * `places` - Where they are.
    /// * `sides` - See [`Depths::draw`].
    fn squares(eye: &Viewpoint, places: &[Mat4], sides: (bool, bool)) -> Depths {
        let mut depths = Depths::new(eye, SIZE);
        let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let corners = corners.map(|[x, y]| Vec3::new(x, y, 0.0));
        for place in places {
            depths.draw((&corners, &[[0, 1, 2], [0, 2, 3]]), *place, sides);
        }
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

    /// Through each gap, at least the middle of one pixel is seen.
    #[test]
    fn what_is_behind_narrow_gaps_is_not_hidden() {
        let pixel = 10.0 / SIZE[1] as f32;
        for index in 0..100 {
            let shift = index as f32 * 0.013 * pixel;
            let bar = |x: f32| {
                let place = Vec3::new(x + shift, 0.0, -5.0);
                Mat4::from_translation(place) * Mat4::from_scale(Vec3::new(1.0, 5.0, 1.0))
            };
            let [open, closed] = [1.01 * pixel, 0.0].map(|gap| {
                let bars = [bar(-1.0 - gap / 2.0), bar(1.0 + gap / 2.0)];
                squares(&eyes()[1], &bars, (false, false))
            });
            assert!(!hides(&open, [shift, 0.0, -8.0], 0.4), "{index}");
            assert!(hides(&closed, [shift, 0.0, -8.0], 0.4), "{index}");
        }
    }
}
