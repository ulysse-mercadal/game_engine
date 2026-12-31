use crate::clip::{Point, Polygon};
use crate::cover::{Cover, UvTriangle};
use crate::{Canvas, Dab, Pixels, Touched};
use glam::{Vec2, Vec3};

/// Side of the squares that sort the triangles, in points.
const CELL: f32 = 32.0;
/// A surface that is turned away further than this gets less paint. It is the cosine of 80
/// degrees.
const SIDE: f32 = 0.173_65;

/// A corner of a triangle seen from the eye, which looks to -Z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub place: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
}

/// Its corners turn to the left for those who see its front.
pub type Triangle = [Corner; 3];

/// How the eye shows the model on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Top left of the picture, in points.
    pub min: Vec2,
    pub size: Vec2,
    /// Points for a length of 1, at a distance of 1 if it depends on it.
    pub scale: f32,
    pub is_perspective: bool,
    /// Nothing is seen closer than this distance.
    pub near: f32,
}

/// What the brush does not reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// What is behind something else.
    pub skips_hidden: bool,
    /// The back of triangles.
    pub skips_back: bool,
    /// What is seen from the side, little by little.
    pub fades_sides: bool,
}

/// How many times a dab may go through the whole image, which is repeated on some models.
const MAX_PASSES: u64 = 4;

/// An image shown by the surface of a model.
pub struct ModelCanvas {
    triangles: Vec<Triangle>,
    /// The triangles after these ones only hide what is behind them.
    painted: usize,
    planes: Vec<Plane>,
    look: Look,
    cover: Cover,
    rules: Rules,
    /// The triangles in each square of the picture.
    cells: Vec<Vec<u32>>,
    columns: usize,
    front: Front,
}

/// The triangle that is in front at each point of the picture.
struct Front {
    width: usize,
    height: usize,
    /// `u32::MAX` if there is none.
    triangles: Vec<u32>,
    depths: Vec<f32>,
}

/// The points whose product with the normal is the offset.
#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: Vec3,
    offset: f32,
}

/// A line from the eye. Its direction goes away by 1, so that lengths along it are depths.
struct Sight {
    origin: Vec3,
    direction: Vec3,
}

impl Look {
    fn center(&self) -> Vec2 {
        self.min + self.size / 2.0
    }

    /// The place must be in front of the eye.
    /// Returns where it is on the screen.
    ///
    /// # Arguments
    ///
    /// * `place` - From the eye.
    fn on_screen(&self, place: Vec3) -> Vec2 {
        let scale = self.scale_at(-place.z);
        self.center() + Vec2::new(place.x, -place.y) * scale
    }

    /// How many points of the screen a length of 1 takes.
    ///
    /// # Arguments
    ///
    /// * `depth` - How far it is from the eye.
    fn scale_at(&self, depth: f32) -> f32 {
        match self.is_perspective {
            true => self.scale / depth,
            false => self.scale,
        }
    }

    /// The line that goes from the eye through a place of the screen.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    fn sight(&self, place: Vec2) -> Sight {
        let aside = (place - self.center()) / self.scale;
        let aside = Vec3::new(aside.x, -aside.y, 0.0);
        match self.is_perspective {
            true => Sight {
                origin: Vec3::ZERO,
                direction: aside - Vec3::Z,
            },
            false => Sight {
                origin: aside,
                direction: Vec3::NEG_Z,
            },
        }
    }

    /// Distance in front of a plane that goes along the sight, whose trace is a straight line
    /// of the picture at `position` along an axis.
    ///
    /// # Arguments
    ///
    /// * `place` - From the eye.
    /// * `axis` - The direction, on the picture.
    /// * `position` - From -1 to 1.
    fn beyond(&self, place: Vec3, axis: Vec3, position: f32) -> f32 {
        let depth = if self.is_perspective { -place.z } else { 1.0 };
        place.dot(axis) * self.scale - position * depth
    }

    /// The part of a triangle inside a square of the picture.
    ///
    /// # Arguments
    ///
    /// * `triangle` - From the eye.
    /// * `low` - The lowest corner of the square.
    /// * `high` - Its highest corner.
    fn cut(&self, triangle: Polygon, low: Vec2, high: Vec2) -> Polygon {
        let [low, high] = [low, high].map(|place| place - self.center());
        triangle
            .cut(|place| self.beyond(place, Vec3::X, low.x))
            .cut(|place| -self.beyond(place, Vec3::X, high.x))
            .cut(|place| self.beyond(place, Vec3::NEG_Y, low.y))
            .cut(|place| -self.beyond(place, Vec3::NEG_Y, high.y))
    }

    /// The part of a triangle that is far enough from the eye.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    fn seen(&self, triangle: &Triangle) -> Polygon {
        let corners = triangle.map(|corner| Point {
            place: corner.place,
            uv: corner.uv,
        });
        Polygon::new(corners).cut(|place| -place.z - self.near)
    }
}

impl Plane {
    /// The plane that a triangle is in.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    fn of(triangle: &Triangle) -> Self {
        let [a, b, c] = triangle.map(|corner| corner.place);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let offset = normal.dot(a);
        Self { normal, offset }
    }

    /// Whether the eye is in front of the plane.
    ///
    /// # Arguments
    ///
    /// * `look` - How the scene is seen.
    fn shows_front(&self, look: &Look) -> bool {
        match look.is_perspective {
            true => self.offset < 0.0,
            false => self.normal.z > 0.0,
        }
    }

    /// `None` for a plane seen from its edge.
    /// Returns how far the sight goes to reach the plane.
    ///
    /// # Arguments
    ///
    /// * `sight` - The line to follow.
    fn depth(&self, sight: &Sight) -> Option<f32> {
        let slope = self.normal.dot(sight.direction);
        let depth = (self.offset - self.normal.dot(sight.origin)) / slope;
        (slope.abs() > 1e-6).then_some(depth)
    }
}

impl ModelCanvas {
    /// Prepares a model to be painted.
    ///
    /// # Arguments
    ///
    /// * `triangles` - Those of the model, from the eye.
    /// * `look` - How the scene is seen.
    /// * `cover` - The size of the image, and how it goes on out of its borders.
    /// * `rules` - What the brush leaves alone.
    pub fn new(triangles: Vec<Triangle>, look: Look, cover: Cover, rules: Rules) -> Self {
        let planes: Vec<_> = triangles.iter().map(Plane::of).collect();
        let columns = (look.size.x / CELL).ceil().max(1.0) as usize;
        let rows = (look.size.y / CELL).ceil().max(1.0) as usize;
        let mut canvas = Self {
            painted: triangles.len(),
            front: Front::new(look.size),
            cells: vec![Vec::new(); columns * rows],
            triangles,
            planes,
            look,
            cover,
            rules,
            columns,
        };
        for index in 0..canvas.triangles.len() {
            canvas.place(index);
        }
        canvas
    }

    /// Adds triangles that show another image.
    ///
    /// # Arguments
    ///
    /// * `others` - From the eye. They hide the model, but are not painted.
    pub fn with_others(mut self, others: impl IntoIterator<Item = Triangle>) -> Self {
        if self.rules.skips_hidden {
            for triangle in others {
                self.planes.push(Plane::of(&triangle));
                self.triangles.push(triangle);
                self.place(self.triangles.len() - 1);
            }
        }
        self
    }

    /// Finds where a triangle is in the picture.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the triangle.
    fn place(&mut self, index: usize) {
        let plane = self.planes[index];
        if plane.normal == Vec3::ZERO || (self.rules.skips_back && !plane.shows_front(&self.look)) {
            return;
        }
        let (low, high) = (self.look.min, self.look.min + self.look.size);
        let seen = self.look.seen(&self.triangles[index]);
        let seen = self.look.cut(seen, low, high);
        let corners = seen.points().iter();
        let corners: Vec<_> = corners
            .map(|it| self.look.on_screen(it.place) - low)
            .collect();
        let ends = corners.iter().map(|corner| (*corner, *corner));
        let ends = ends.reduce(|(low, high), (corner, _)| (low.min(corner), high.max(corner)));
        let Some((low, high)) = ends else {
            return;
        };
        let last = self.cells.len() / self.columns - 1;
        let cell = |place: f32, last: usize| ((place / CELL) as usize).min(last);
        let rows = cell(low.y, last)..=cell(high.y, last);
        for row in rows.filter(|_| index < self.painted) {
            for column in cell(low.x, self.columns - 1)..=cell(high.x, self.columns - 1) {
                self.cells[row * self.columns + column].push(index as u32);
            }
        }
        if self.rules.skips_hidden {
            let look = self.look;
            let depth = |place: Vec2| plane.depth(&look.sight(place + look.min));
            self.front.draw(index as u32, &corners, depth);
        }
    }

    /// The triangles that may be in a square of the picture.
    ///
    /// # Arguments
    ///
    /// * `low` - The lowest corner of the square, on the screen.
    /// * `high` - Its highest corner.
    fn near(&self, low: Vec2, high: Vec2) -> Vec<u32> {
        let rows = self.cells.len() / self.columns;
        let cells = |low: f32, high: f32, count: usize| {
            let low = (low / CELL).floor().max(0.0) as usize;
            let high = ((high / CELL).floor() + 1.0).max(0.0) as usize;
            low..high.min(count)
        };
        let [low, high] = [low, high].map(|place| place - self.look.min);
        let mut found = Vec::new();
        for row in cells(low.y, high.y, rows) {
            for column in cells(low.x, high.x, self.columns) {
                found.extend(&self.cells[row * self.columns + column]);
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Puts the triangles that are the closest to the middle of the brush before the others, if the
    /// brush may stop before the last one. See [`MAX_PASSES`].
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the brush, on the screen.
    /// * `found` - The triangles that may be under the brush.
    fn nearest_first(&self, center: Vec2, found: Vec<u32>) -> Vec<u32> {
        let passes = found.iter().map(|index| {
            let [a, b, c] = self.triangles[*index as usize].map(|corner| corner.uv);
            (b - a).perp_dot(c - a).abs() / 2.0
        });
        if passes.sum::<f32>() <= MAX_PASSES as f32 {
            return found;
        }
        let under = self.hit(center).map(|(index, _)| index);
        let distance = |index: u32| {
            let seen = self.look.seen(&self.triangles[index as usize]);
            let points = seen.points();
            let middle = points.iter().map(|it| it.place).sum::<Vec3>() / points.len() as f32;
            match under == Some(index) {
                true => 0.0,
                false => self.look.on_screen(middle).distance(center),
            }
        };
        let mut found: Vec<_> = found.into_iter().map(|it| (distance(it), it)).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, index)| index).collect()
    }

    /// The point of the surface that is seen at a place of the screen, from the eye.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    pub fn surface(&self, place: Vec2) -> Option<Vec3> {
        let (index, weights) = self.hit(place)?;
        let [a, b, c] = self.triangles[index as usize].map(|corner| corner.place);
        Some(a * weights.x + b * weights.y + c * weights.z)
    }

    /// The first triangle at a place of the screen, and how close it is to each corner. The border
    /// of the triangle may be a bit before the place, in the same pixel.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    fn hit(&self, place: Vec2) -> Option<(u32, Vec3)> {
        let sight = self.look.sight(place);
        if let Some(index) = self.known_front(place) {
            if index as usize >= self.painted {
                return None;
            }
            let point =
                sight.origin + sight.direction * self.planes[index as usize].depth(&sight)?;
            let weights = weights(&self.triangles[index as usize], point).max(Vec3::ZERO);
            return Some((index, weights / weights.element_sum()));
        }
        let hits = self.cell(place).iter().filter_map(|index| {
            let index = *index;
            let depth = self.planes[index as usize].depth(&sight)?;
            let point = sight.origin + sight.direction * depth;
            let weights = weights(&self.triangles[index as usize], point);
            let is_in = weights.min_element() >= -1e-4 && depth >= self.look.near;
            is_in.then_some((depth, index, weights))
        });
        let (_, index, weights) = hits.min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((index, weights))
    }

    /// The triangles that may be at a place of the screen.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    fn cell(&self, place: Vec2) -> &[u32] {
        let inside = place - self.look.min;
        if inside.min_element() < 0.0 || !inside.cmplt(self.look.size).all() {
            return &[];
        }
        let [column, row] = (inside / CELL).to_array().map(|it| it as usize);
        self.cells
            .get(row * self.columns + column)
            .map_or(&[], Vec::as_slice)
    }

    /// The triangle that was drawn at a place of the screen.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    fn known_front(&self, place: Vec2) -> Option<u32> {
        let inside = place - self.look.min;
        let is_known = self.rules.skips_hidden && inside.min_element() >= 0.0;
        is_known.then(|| self.front.at(inside)).flatten()
    }

    /// The pixel at a place of the screen. A small brush may not reach its center.
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the brush, on the screen.
    fn under(&self, center: Vec2) -> Option<Touched> {
        let (index, weights) = self.hit(center)?;
        let place = self.surface(center)?;
        let visibility = self.visibility(index, place, center, weights);
        let pixel = self.at(center)?.as_uvec2().min(self.cover.size - 1);
        (visibility > 0.0).then_some(Touched {
            index: pixel.y * self.cover.size.x + pixel.x,
            place: center,
            distance: 0.0,
            visibility,
        })
    }

    /// How much the user sees of a point of a triangle.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the triangle.
    /// * `place` - The point, from the eye.
    /// * `on_screen` - Where the point is on the screen.
    /// * `weights` - How close it is to each corner.
    fn visibility(&self, index: u32, place: Vec3, on_screen: Vec2, weights: Vec3) -> f32 {
        let inside = on_screen - self.look.min;
        let is_in_view = inside.cmpge(Vec2::ZERO).all() && inside.cmplt(self.look.size).all();
        if !is_in_view || self.is_hidden(index, place, on_screen) {
            return 0.0;
        }
        if !self.rules.fades_sides {
            return 1.0;
        }
        let [a, b, c] = self.triangles[index as usize].map(|corner| corner.normal);
        let normal = (a * weights.x + b * weights.y + c * weights.z).normalize_or_zero();
        let to_eye = match self.look.is_perspective {
            true => -place.normalize_or_zero(),
            false => Vec3::Z,
        };
        let facing = match self.rules.skips_back {
            true => normal.dot(to_eye),
            false => normal.dot(to_eye).abs(),
        };
        (facing / SIDE).clamp(0.0, 1.0)
    }

    /// Whether something is in front of a point of a triangle. A surface that goes on in another
    /// triangle is not behind itself.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the triangle.
    /// * `place` - The point, from the eye.
    /// * `on_screen` - Where the point is on the screen.
    fn is_hidden(&self, index: u32, place: Vec3, on_screen: Vec2) -> bool {
        let inside = on_screen - self.look.min;
        let front = match self.rules.skips_hidden {
            true => self.front.at(inside),
            false => None,
        };
        let Some(front) = front.filter(|_| !self.front.is_beside(inside, index)) else {
            return false;
        };
        let depth = -place.z;
        let front = self.planes[front as usize].depth(&self.look.sight(on_screen));
        let tolerance = depth.abs() * 1e-3 + 2.0 / self.look.scale_at(depth);
        front.is_some_and(|front| depth > front + tolerance)
    }
}

impl Canvas for ModelCanvas {
    fn touch(&self, dab: &Dab, found: &mut dyn FnMut(Touched)) -> u64 {
        let (low, high) = (dab.center - dab.radius, dab.center + dab.radius);
        let pixels = u64::from(self.cover.size.x) * u64::from(self.cover.size.y);
        let mut visited = 0;
        let mut under = self.under(dab.center);
        let near = self.nearest_first(dab.center, self.near(low, high));
        let count = near.len() as u64;
        for index in near {
            if visited > pixels * MAX_PASSES {
                break;
            }
            let triangle = &self.triangles[index as usize];
            let part = self.look.cut(self.look.seen(triangle), low, high);
            let mut corners = [Vec2::ZERO; 16];
            let points = part.points();
            corners
                .iter_mut()
                .zip(points)
                .for_each(|(to, from)| *to = from.uv);
            let uvs = UvTriangle(triangle.map(|corner| corner.uv));
            let [a, b, c] = triangle.map(|corner| corner.place);
            let touch = |pixel, weights: Vec3| {
                visited += 1;
                let place = a * weights.x + b * weights.y + c * weights.z;
                if -place.z < self.look.near {
                    return;
                }
                let on_screen = self.look.on_screen(place);
                let Some(distance) = dab.distance(on_screen) else {
                    return;
                };
                let visibility = self.visibility(index, place, on_screen, weights);
                if visibility > 0.0 {
                    under.take_if(|under| under.index == pixel);
                    found(Touched {
                        index: pixel,
                        place: on_screen,
                        distance,
                        visibility,
                    });
                }
            };
            self.cover.visit_part(&uvs, &corners[..points.len()], touch);
        }
        if let Some(under) = under {
            found(under);
        }
        count + visited
    }

    fn at(&self, place: Vec2) -> Option<Vec2> {
        let (index, weights) = self.hit(place)?;
        let [a, b, c] = self.triangles[index as usize].map(|corner| corner.uv);
        let uv = a * weights.x + b * weights.y + c * weights.z;
        Some(self.cover.point(uv))
    }

    /// All those that the model shows.
    fn area(&self, _: Vec2, _: &Pixels, _: f32) -> Vec<u32> {
        let count = self.cover.size.x * self.cover.size.y;
        let mut is_shown = vec![false; count as usize];
        let mut left = count;
        for triangle in &self.triangles[..self.painted] {
            let uvs = UvTriangle(triangle.map(|corner| corner.uv));
            if left == 0 || self.cover.is_whole(&uvs) {
                return (0..count).collect();
            }
            self.cover.visit(&uvs, |index, _| {
                let is_known = std::mem::replace(&mut is_shown[index as usize], true);
                left -= u32::from(!is_known);
            });
        }
        let shown = (0..count).zip(is_shown).filter(|(_, is_shown)| *is_shown);
        shown.map(|(index, _)| index).collect()
    }
}

/// How close a point of a triangle is to each corner. A number is below 0 out of it.
///
/// # Arguments
///
/// * `triangle` - The triangle.
/// * `point` - From the eye, in the plane of the triangle.
fn weights(triangle: &Triangle, point: Vec3) -> Vec3 {
    let [a, b, c] = triangle.map(|corner| corner.place);
    let normal = (b - a).cross(c - a);
    let area = normal.length_squared();
    let part = |from: Vec3, to: Vec3| (to - from).cross(point - from).dot(normal) / area;
    Vec3::new(part(b, c), part(c, a), part(a, b))
}

impl Front {
    /// An empty picture.
    ///
    /// # Arguments
    ///
    /// * `size` - In points of the screen.
    fn new(size: Vec2) -> Self {
        let [width, height] = size.ceil().max(Vec2::ONE).to_array().map(|it| it as usize);
        Self {
            width,
            height,
            triangles: vec![u32::MAX; width * height],
            depths: vec![f32::INFINITY; width * height],
        }
    }

    /// Draws a polygon without holes, whose corners start from the top left of the picture.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the triangle.
    /// * `corners` - In order.
    /// * `depth` - How far the polygon is at a place, from the top left of the picture.
    fn draw(&mut self, index: u32, corners: &[Vec2], depth: impl Fn(Vec2) -> Option<f32>) {
        let rows = corners.iter().map(|corner| corner.y);
        let (top, bottom) = rows.fold((f32::MAX, f32::MIN), |(top, bottom), y| {
            (top.min(y), bottom.max(y))
        });
        let first = (top - 0.5).ceil().max(0.0) as usize;
        for row in first..self.height {
            let y = row as f32 + 0.5;
            if y > bottom {
                return;
            }
            let Some((left, right)) = crossed(corners, y) else {
                continue;
            };
            let start = (left - 0.5).ceil().max(0.0) as usize;
            for column in start..self.width {
                let x = column as f32 + 0.5;
                if x > right {
                    break;
                }
                let position = row * self.width + column;
                let depth = depth(Vec2::new(x, y));
                if let Some(depth) = depth.filter(|depth| *depth < self.depths[position]) {
                    self.depths[position] = depth;
                    self.triangles[position] = index;
                }
            }
        }
    }

    /// The triangle in front at a place.
    ///
    /// # Arguments
    ///
    /// * `place` - From the top left of the picture.
    fn at(&self, place: Vec2) -> Option<u32> {
        let [x, y] = place.to_array().map(|it| it as usize);
        let index = *self.triangles.get(y * self.width + x)?;
        (x < self.width && index != u32::MAX).then_some(index)
    }

    /// Whether a triangle is in front right next to a place: its border is drawn no better.
    ///
    /// # Arguments
    ///
    /// * `place` - From the top left of the picture.
    /// * `index` - The number of the triangle.
    fn is_beside(&self, place: Vec2, index: u32) -> bool {
        let steps = [-1.0, 0.0, 1.0];
        let near = steps.iter().flat_map(|x| steps.map(|y| Vec2::new(*x, y)));
        near.into_iter().any(|step| {
            let place = place + step;
            place.min_element() >= 0.0 && self.at(place) == Some(index)
        })
    }
}

/// Where a line of the picture enters and leaves a polygon.
///
/// # Arguments
///
/// * `corners` - In order.
/// * `y` - Where the line is, from the top.
fn crossed(corners: &[Vec2], y: f32) -> Option<(f32, f32)> {
    let sides = corners.iter().zip(corners.iter().cycle().skip(1));
    let crossed = sides.filter(|(a, b)| (a.y <= y) != (b.y <= y));
    let places = crossed.map(|(a, b)| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
    let places = places.map(|x| (x, x));
    places.reduce(|(left, right), (x, _)| (left.min(x), right.max(x)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::UVec2;
    use scene_types::Wrap;
    use std::collections::BTreeMap;

    const LOOK: Look = Look {
        min: Vec2::new(10.0, 20.0),
        size: Vec2::splat(200.0),
        scale: 100.0,
        is_perspective: true,
        near: 0.1,
    };
    const FLAT: Look = Look {
        is_perspective: false,
        ..LOOK
    };
    const COVER: Cover = Cover {
        size: UVec2::splat(64),
        wrap: [Wrap::Repeat; 2],
    };
    const ALL: Rules = Rules {
        skips_hidden: false,
        skips_back: false,
        fades_sides: false,
    };
    const CAREFUL: Rules = Rules {
        skips_hidden: true,
        skips_back: true,
        fades_sides: true,
    };

    /// A square of side 2 that faces the eye. It shows the whole height of the image, from
    /// `left` to `right`.
    ///
    /// # Arguments
    ///
    /// * `depth` - How far it is from the eye.
    /// * `left` - Texture coordinate of its left side.
    /// * `right` - Texture coordinate of its right side.
    fn square(depth: f32, [left, right]: [f32; 2]) -> [Triangle; 2] {
        let corner = |x: f32, y: f32| Corner {
            place: Vec3::new(x, y, -depth),
            normal: Vec3::Z,
            uv: Vec2::new(if x < 0.0 { left } else { right }, (1.0 - y) / 2.0),
        };
        let [a, b, c, d] = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        [[a, b, c], [a, c, d]]
    }

    /// What a brush touches, by pixel.
    ///
    /// # Arguments
    ///
    /// * `canvas` - What shows the image.
    /// * `center` - On the screen.
    /// * `radius` - In points of the screen.
    fn touched(canvas: &ModelCanvas, center: Vec2, radius: f32) -> BTreeMap<u32, Touched> {
        let mut found = BTreeMap::new();
        canvas.touch(&Dab { center, radius }, &mut |it| {
            _ = found.insert(it.index, it)
        });
        found
    }

    /// Without the rule, the brush goes through.
    #[test]
    fn what_shows_another_image_only_hides() {
        let wall = square(1.0, [0.0, 1.0]);
        let screen = wall.map(|triangle| {
            triangle.map(|corner| Corner {
                place: Vec3::new(
                    corner.place.x / 4.0,
                    corner.place.y / 4.0,
                    corner.place.z / 2.0,
                ),
                ..corner
            })
        });
        let canvas = ModelCanvas::new(wall.to_vec(), LOOK, COVER, CAREFUL);
        let middle = LOOK.center();
        let corner = LOOK.on_screen(wall[0][0].place * Vec3::new(0.9, 0.9, 1.0));
        assert!(canvas.at(middle).is_some());
        let blank = Pixels::new([64; 2], vec![0; 64 * 64 * 4]);
        let all = canvas.area(middle, &blank, 0.0);
        let canvas = canvas.with_others(screen);
        assert!(canvas.at(middle).is_none(), "the other one is in front");
        assert!(canvas.at(corner).is_some());
        assert_eq!(canvas.area(middle, &blank, 0.0), all);
        let canvas = ModelCanvas::new(wall.to_vec(), LOOK, COVER, ALL).with_others(screen);
        assert!(canvas.at(middle).is_some());
    }

    /// The square fills the picture, so a pixel takes 200 / 64 points.
    #[test]
    fn the_brush_touches_the_pixels_seen_under_it() {
        for look in [LOOK, FLAT] {
            let canvas = ModelCanvas::new(square(1.0, [0.0, 1.0]).to_vec(), look, COVER, CAREFUL);
            let center = LOOK.min + 50.0;
            let found = touched(&canvas, center, 20.0);
            let expected = std::f32::consts::PI * (20.0_f32 * 64.0 / 200.0).powi(2);
            assert!(
                (found.len() as f32 - expected).abs() < 12.0,
                "{}",
                found.len()
            );
            for touched in found.values() {
                let pixel = Vec2::new((touched.index % 64) as f32, (touched.index / 64) as f32);
                let place = LOOK.min + (pixel + 0.5) * 200.0 / 64.0;
                assert!(place.distance(touched.place) < 0.01);
                assert_eq!(touched.visibility, 1.0);
            }
            let at = canvas.at(center).unwrap();
            assert!(at.distance(Vec2::splat(16.0)) < 0.01, "{at}");
            assert_eq!(canvas.at(LOOK.min - 1.0), None);
            let surface = canvas.surface(center).unwrap();
            assert!(
                surface.distance(Vec3::new(-0.5, 0.5, -1.0)) < 1e-4,
                "{surface}"
            );
        }
    }

    /// A pixel takes more than 3 points, so the brush is between the centers of 4 of them.
    #[test]
    fn a_brush_smaller_than_a_pixel_paints_the_one_under_it() {
        for rules in [CAREFUL, ALL] {
            let canvas = ModelCanvas::new(square(1.0, [0.0, 1.0]).to_vec(), LOOK, COVER, rules);
            let center = LOOK.min + 50.0 + 0.1;
            let found = touched(&canvas, center, 1.0);
            assert_eq!(found.keys().collect::<Vec<_>>(), [&(16 * 64 + 16)]);
            assert_eq!(found[&(16 * 64 + 16)].distance, 0.0);
            assert!(touched(&canvas, LOOK.min - 5.0, 1.0).is_empty());
        }
    }

    /// The square behind is larger on the image, and hidden except when it is asked for.
    #[test]
    fn what_is_hidden_is_not_painted() {
        let mut both = square(1.0, [0.0, 0.5]).to_vec();
        both.extend(square(1.5, [0.5, 1.0]));
        let center = LOOK.min + 100.0;
        let is_behind = |it: &&u32| **it % 64 >= 32;
        for (rules, sees_behind) in [(CAREFUL, false), (ALL, true)] {
            let canvas = ModelCanvas::new(both.clone(), LOOK, COVER, rules);
            let found = touched(&canvas, center, 40.0);
            assert_eq!(found.keys().any(|it| is_behind(&it)), sees_behind);
            assert!(found.keys().any(|it| !is_behind(&it)));
            assert!(canvas.at(center).unwrap().x <= 32.0);
        }
    }

    #[test]
    fn the_back_is_only_painted_when_it_is_seen() {
        let turned = square(1.0, [0.0, 1.0]).map(|[a, b, c]| [a, c, b]);
        for (rules, is_painted) in [(CAREFUL, false), (ALL, true)] {
            let canvas = ModelCanvas::new(turned.to_vec(), LOOK, COVER, rules);
            let found = touched(&canvas, LOOK.min + 100.0, 20.0);
            assert_eq!(!found.is_empty(), is_painted);
        }
    }

    #[test]
    fn paint_fades_on_a_surface_seen_from_the_side() {
        let angle = 85.0_f32.to_radians();
        let square = square(3.0, [0.0, 1.0]).map(|triangle| {
            triangle.map(|corner| Corner {
                normal: Vec3::new(angle.sin(), 0.0, angle.cos()),
                ..corner
            })
        });
        let canvas = ModelCanvas::new(square.to_vec(), FLAT, COVER, CAREFUL);
        let found = touched(&canvas, LOOK.min + 100.0, 10.0);
        let first = found.values().next().unwrap();
        assert!((0.45..0.55).contains(&first.visibility), "{first:?}");
    }

    /// The floor goes from behind the eye to far ahead, with an image for each length of 1. The
    /// brush is 45 degrees down.
    #[test]
    fn a_floor_that_goes_under_the_eye_can_be_painted() {
        let corner = |x: f32, z: f32| Corner {
            place: Vec3::new(x, -1.0, z),
            normal: Vec3::Y,
            uv: Vec2::new(x, z),
        };
        let floor = [corner(-50.0, 50.0), corner(50.0, 50.0), corner(0.0, -90.0)];
        let canvas = ModelCanvas::new(vec![floor], LOOK, COVER, CAREFUL);
        let center = LOOK.min + Vec2::new(100.0, 199.0);
        let found = touched(&canvas, center, 30.0);
        assert!(!found.is_empty());
        assert!(found.values().all(|it| it.place.is_finite()));
        let above = touched(&canvas, LOOK.min + Vec2::new(100.0, 40.0), 30.0);
        assert!(above.is_empty());
    }

    #[test]
    fn a_model_shows_an_area_of_the_image() {
        let canvas = ModelCanvas::new(square(1.0, [0.0, 0.5]).to_vec(), LOOK, COVER, ALL);
        let pixels = Pixels::new([64, 64], vec![0; 64 * 64 * 4]);
        let area = canvas.area(Vec2::ZERO, &pixels, 0.0);
        assert_eq!(area.len(), 32 * 64);
        assert!(area.iter().all(|index| index % 64 < 32));
    }

    /// Each tile shows the whole image, and the one in the middle comes last.
    #[test]
    fn a_large_brush_paints_what_is_at_its_center_first() {
        let tile = |column: i32, row: i32| {
            let place = Vec3::new(column as f32, row as f32, 0.0) * 0.4;
            square(1.0, [0.0, 1.0]).map(|triangle| {
                triangle.map(|corner| Corner {
                    place: corner.place * Vec3::new(0.2, 0.2, 1.0) + place,
                    ..corner
                })
            })
        };
        let places = (-2..=2).flat_map(|row| (-2..=2).map(move |column| (column, row)));
        let around = places.filter(|place| *place != (0, 0));
        let mut tiles: Vec<_> = around.flat_map(|(column, row)| tile(column, row)).collect();
        tiles.extend(tile(0, 0));
        let canvas = ModelCanvas::new(tiles, FLAT, COVER, CAREFUL);
        let mut closest = vec![f32::MAX; 64 * 64];
        let dab = Dab {
            center: FLAT.center(),
            radius: 100.0,
        };
        canvas.touch(&dab, &mut |it| {
            let known = &mut closest[it.index as usize];
            *known = known.min(it.distance);
        });
        for pixel in [32 * 64 + 32, 24 * 64 + 40, 40 * 64 + 24] {
            assert!(closest[pixel] < 0.1, "{pixel}: {}", closest[pixel]);
        }
    }

    /// Both walls show the whole image, and the brush covers them.
    #[test]
    fn what_is_hidden_takes_time_too() {
        let mut both = square(1.0, [0.0, 1.0]).to_vec();
        both.extend(square(1.5, [0.0, 1.0]));
        let canvas = ModelCanvas::new(both, FLAT, COVER, CAREFUL);
        let dab = Dab {
            center: FLAT.center(),
            radius: 200.0,
        };
        assert!(canvas.touch(&dab, &mut |_| {}) >= 2 * 64 * 64);
    }
}
