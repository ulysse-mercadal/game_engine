use glam::{IVec2, UVec2, Vec2, Vec3};
use scene_types::Wrap;

/// The pixels of an image that triangles show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cover {
    pub size: UVec2,
    /// What is shown out of the image.
    pub wrap: [Wrap; 2],
}

/// Where the corners of a triangle are in an image, whose sides have a length of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvTriangle(pub [Vec2; 3]);

/// How far a triangle is followed around its center, in images. Further, it only shows the
/// same pixels again.
const REACH: f32 = 32.0;
/// The same for the part of a triangle that is under a brush.
const PART_REACH: f32 = 1.0;

/// Corners of pixels that a triangle just touches count as inside.
const TOLERANCE: f32 = 1e-4;

impl Cover {
    /// Calls `found` with the position of each pixel whose center is in the triangle, and how
    /// close it is to each corner. The sum of these numbers is 1.
    pub fn visit(&self, triangle: &UvTriangle, found: impl FnMut(u32, Vec3)) {
        self.visit_near(triangle, &triangle.0, REACH, found);
    }

    /// The same, near some points only.
    pub fn visit_part(&self, triangle: &UvTriangle, part: &[Vec2], found: impl FnMut(u32, Vec3)) {
        self.visit_near(triangle, part, PART_REACH, found);
    }

    fn visit_near(
        &self,
        UvTriangle(corners): &UvTriangle,
        part: &[Vec2],
        reach: f32,
        mut found: impl FnMut(u32, Vec3),
    ) {
        let size = self.size.as_vec2();
        let [a, b, c] = corners.map(|corner| corner * size);
        let (to_b, to_c) = (b - a, c - a);
        let area = to_b.perp_dot(to_c);
        let center = part.iter().sum::<Vec2>() / part.len().max(1) as f32 * size;
        let part = part.iter().map(|point| *point * size);
        let part = part.map(|point| (point, point));
        let part = part.reduce(|(low, high), (point, _)| (low.min(point), high.max(point)));
        let Some((low, high)) = part.filter(|_| area.abs() > f32::MIN_POSITIVE) else {
            return;
        };
        let (low, high) = (
            low.max(center - size * reach),
            high.min(center + size * reach),
        );
        let [low, high] = [low.floor(), high.ceil()].map(|it| self.shown(it).as_ivec2());
        for y in low.y..high.y {
            let row = y as f32 + 0.5;
            let Some((left, right)) = row_of([a, b, c], row) else {
                continue;
            };
            let left = low.x.max(left.floor() as i32 - 1);
            let right = high.x.min(right.ceil() as i32 + 1);
            for x in left..right {
                let point = IVec2::new(x, y).as_vec2() + 0.5 - a;
                let of_b = point.perp_dot(to_c) / area;
                let of_c = to_b.perp_dot(point) / area;
                let weights = Vec3::new(1.0 - of_b - of_c, of_b, of_c);
                if weights.min_element() >= -TOLERANCE {
                    found(self.index(x, y), weights);
                }
            }
        }
    }

    /// Past the borders of an image that is not repeated, only the first pixels count.
    fn shown(&self, point: Vec2) -> Vec2 {
        let limit = |axis: usize| match self.wrap[axis] {
            Wrap::Clamp => point[axis].clamp(-1.0, self.size[axis] as f32 + 1.0),
            Wrap::Repeat | Wrap::Mirror => point[axis],
        };
        Vec2::new(limit(0), limit(1))
    }

    fn index(&self, x: i32, y: i32) -> u32 {
        let [x, y] = [(x, 0), (y, 1)].map(|(place, axis)| {
            let side = self.size[axis] as i32;
            let place = match self.wrap[axis] {
                Wrap::Repeat => place.rem_euclid(side),
                Wrap::Clamp => place.clamp(0, side - 1),
                Wrap::Mirror => {
                    let place = place.rem_euclid(2 * side);
                    place.min(2 * side - 1 - place)
                }
            };
            place as u32
        });
        y * self.size.x + x
    }

    /// The point of the image, in pixels, that is shown for these coordinates.
    pub fn point(&self, uv: Vec2) -> Vec2 {
        let point = uv * self.size.as_vec2();
        let pixel = point.floor();
        let index = self.index(pixel.x as i32, pixel.y as i32);
        let shown = UVec2::new(index % self.size.x, index / self.size.x);
        shown.as_vec2() + (point - pixel)
    }

    /// Whether a triangle is so large that it surely shows the whole image.
    pub fn is_whole(&self, UvTriangle([a, b, c]): &UvTriangle) -> bool {
        (*b - *a).perp_dot(*c - *a).abs() > 16.0 && !self.wrap.contains(&Wrap::Clamp)
    }
}

/// Where a row enters and leaves a triangle. A bit more is taken for the tolerance.
fn row_of(corners: [Vec2; 3], row: f32) -> Option<(f32, f32)> {
    let [a, b, c] = corners;
    let ends = [(a, b), (b, c), (c, a)].into_iter().filter_map(|(a, b)| {
        let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
        let slack = (b.y - a.y) * 2.0 * TOLERANCE + 1e-3;
        if row < a.y - slack || row > b.y + slack {
            return None;
        }
        let part = ((row - a.y) / (b.y - a.y)).clamp(0.0, 1.0);
        // The whole side is in the row.
        let part = if part.is_nan() {
            0.0..=1.0
        } else {
            part..=part
        };
        let [first, last] = [*part.start(), *part.end()].map(|it| a.x + (b.x - a.x) * it);
        Some((first.min(last), first.max(last)))
    });
    ends.reduce(|(left, right), (first, last)| (left.min(first), right.max(last)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(wrap: Wrap, corners: [[f32; 2]; 3]) -> Vec<u32> {
        let cover = Cover {
            size: UVec2::new(4, 2),
            wrap: [wrap; 2],
        };
        let mut found = Vec::new();
        let triangle = UvTriangle(corners.map(Vec2::from));
        cover.visit(&triangle, |index, weights| {
            assert!((weights.element_sum() - 1.0).abs() < 1e-5);
            found.push(index);
        });
        found.sort_unstable();
        found
    }

    #[test]
    fn a_triangle_shows_the_pixels_in_it() {
        let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        assert_eq!(found(Wrap::Repeat, corners), [0, 1, 2, 4]);
        // Turned the other way.
        let corners = [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0]];
        assert_eq!(found(Wrap::Repeat, corners), [0, 1, 2, 4]);
        assert!(found(Wrap::Repeat, [[0.0; 2]; 3]).is_empty());
    }

    /// It would take ages to go through all of it.
    #[test]
    fn a_huge_triangle_shows_the_whole_image_at_once() {
        let mut shown = found(Wrap::Repeat, [[-1e6, -1e6], [1e6, -1e6], [0.0, 2e6]]);
        shown.dedup();
        assert_eq!(shown, [0, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn an_image_goes_on_out_of_its_borders() {
        let corners = [[-1.0, 0.0], [0.0, 0.0], [-1.0, 1.0]];
        assert_eq!(found(Wrap::Repeat, corners), [0, 1, 2, 4]);
        assert_eq!(found(Wrap::Mirror, corners), [1, 2, 3, 7]);
        // Only the pixels right after the border count, and none of them is in it here.
        assert_eq!(
            found(Wrap::Clamp, [[1.0, 0.0], [90.0, 0.0], [1.0, 90.0]]),
            [3, 7, 7]
        );
    }
}
