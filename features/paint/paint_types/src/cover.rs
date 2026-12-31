use glam::{BVec2, IVec2, UVec2, Vec2, Vec2Swizzles, Vec3};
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

/// A triangle that shows the whole image has at least twice this area, in images.
const WHOLE_AREA: f32 = 16.0;
/// The radius of a circle that has a whole image in it wherever its center is, in images. A
/// mirrored image is only whole again after two of them.
const WHOLE_RADIUS: f32 = 0.71;

/// Corners of pixels that a triangle just touches count as inside.
const TOLERANCE: f32 = 1e-4;

impl Cover {
    /// Calls `found` with the position of each pixel whose center is in the triangle, and how
    /// close it is to each corner. The sum of these numbers is 1. Where the triangle goes on along
    /// a repeated image, it is only followed until the same pixels come again.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `found` - Gets each pixel.
    pub fn visit(&self, triangle: &UvTriangle, mut found: impl FnMut(u32, Vec3)) {
        if !self.is_tall(triangle) {
            return self.visit_near(triangle, &triangle.0, REACH, self.period(0), found);
        }
        let turned = Self {
            size: self.size.yx(),
            wrap: [self.wrap[1], self.wrap[0]],
        };
        let triangle = UvTriangle(triangle.0.map(|corner| corner.yx()));
        let limit = turned.period(0);
        turned.visit_near(&triangle, &triangle.0, REACH, limit, |index, weights| {
            let (x, y) = (index / turned.size.x, index % turned.size.x);
            found(y * self.size.x + x, weights);
        });
    }

    /// How many pixels in a row show all those of an image, even if it is repeated.
    ///
    /// # Arguments
    ///
    /// * `axis` - 0 along the rows, 1 along the columns.
    fn period(&self, axis: usize) -> usize {
        let side = self.size[axis] as usize;
        match self.wrap[axis] {
            Wrap::Repeat => side,
            Wrap::Mirror => 2 * side,
            Wrap::Clamp => usize::MAX,
        }
    }

    /// Whether a triangle goes on along the columns of a repeated image, further than along its rows.
    ///
    /// # Arguments
    ///
    /// * `corners` - The corners of the triangle, in texture coordinates.
    fn is_tall(&self, UvTriangle(corners): &UvTriangle) -> bool {
        let [a, b, c] = corners.map(|corner| self.shown(corner * self.size.as_vec2()));
        let sides = a.max(b).max(c) - a.min(b).min(c);
        sides.y > sides.x && sides.y > self.period(1) as f32
    }

    /// The same, near some points only.
    ///
    /// # Arguments
    ///
    /// * `triangle` - The triangle.
    /// * `part` - The points, as how close each one is to the corners of the triangle.
    /// * `found` - Gets each pixel.
    pub fn visit_part(&self, triangle: &UvTriangle, part: &[Vec2], found: impl FnMut(u32, Vec3)) {
        self.visit_near(triangle, part, PART_REACH, usize::MAX, found);
    }

    /// Finds the pixels of a triangle around some points of the image.
    ///
    /// # Arguments
    ///
    /// * `corners` - The corners of the triangle, in texture coordinates.
    /// * `part` - The points, in texture coordinates.
    /// * `reach` - How far a pixel can be, in images.
    /// * `limit` - How many pixels to find in each row at most.
    /// * `found` - Gets each pixel, with how close it is to each corner.
    fn visit_near(
        &self,
        UvTriangle(corners): &UvTriangle,
        part: &[Vec2],
        reach: f32,
        limit: usize,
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
            let inside = (left..right).filter_map(|x| {
                let point = IVec2::new(x, y).as_vec2() + 0.5 - a;
                let of_b = point.perp_dot(to_c) / area;
                let of_c = to_b.perp_dot(point) / area;
                let weights = Vec3::new(1.0 - of_b - of_c, of_b, of_c);
                (weights.min_element() >= -TOLERANCE).then_some((x, weights))
            });
            for (x, weights) in inside.take(limit) {
                found(self.index(x, y), weights);
            }
        }
    }

    /// Past the borders of an image that is not repeated, only the first pixels count.
    ///
    /// # Arguments
    ///
    /// * `point` - In pixels, before the image is repeated.
    fn shown(&self, point: Vec2) -> Vec2 {
        let limit = |axis: usize| match self.wrap[axis] {
            Wrap::Clamp => point[axis].clamp(-1.0, self.size[axis] as f32 + 1.0),
            Wrap::Repeat | Wrap::Mirror => point[axis],
        };
        Vec2::new(limit(0), limit(1))
    }

    /// The number of a pixel once the image is repeated.
    ///
    /// # Arguments
    ///
    /// * `x` - Its column, that may be out of the image.
    /// * `y` - Its row, that may be out of the image.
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
    ///
    /// # Arguments
    ///
    /// * `uv` - Texture coordinates.
    pub fn point(&self, uv: Vec2) -> Vec2 {
        let point = uv * self.size.as_vec2();
        let pixel = point.floor();
        let index = self.index(pixel.x as i32, pixel.y as i32);
        let shown = UVec2::new(index % self.size.x, index / self.size.x);
        let inside = point - pixel;
        let is_turned = |axis: usize| {
            let side = self.size[axis] as f32;
            self.wrap[axis] == Wrap::Mirror && pixel[axis].rem_euclid(2.0 * side) >= side
        };
        let is_turned = BVec2::new(is_turned(0), is_turned(1));
        shown.as_vec2() + Vec2::select(is_turned, 1.0 - inside, inside)
    }

    /// Whether a triangle is so large that it surely shows the whole image.
    ///
    /// # Arguments
    ///
    /// * `a` - A corner, in texture coordinates.
    /// * `b` - The second corner.
    /// * `c` - The third corner.
    pub fn is_whole(&self, UvTriangle([a, b, c]): &UvTriangle) -> bool {
        let area = (*b - *a).perp_dot(*c - *a).abs();
        let around = a.distance(*b) + b.distance(*c) + c.distance(*a);
        let needed = match self.wrap.contains(&Wrap::Mirror) {
            true => 2.0 * WHOLE_RADIUS,
            false => WHOLE_RADIUS,
        };
        area > WHOLE_AREA && area / around >= needed && !self.wrap.contains(&Wrap::Clamp)
    }
}

/// Where a row enters and leaves a triangle. A bit more is taken for the tolerance. A side that is
/// flat is whole in its row.
///
/// # Arguments
///
/// * `corners` - In pixels.
/// * `row` - The middle of the row, in pixels.
fn row_of(corners: [Vec2; 3], row: f32) -> Option<(f32, f32)> {
    let [a, b, c] = corners;
    let ends = [(a, b), (b, c), (c, a)].into_iter().filter_map(|(a, b)| {
        let (a, b) = if a.y < b.y { (a, b) } else { (b, a) };
        let slack = (b.y - a.y) * 2.0 * TOLERANCE + 1e-3;
        if row < a.y - slack || row > b.y + slack {
            return None;
        }
        let part = ((row - a.y) / (b.y - a.y)).clamp(0.0, 1.0);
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

    /// The pixels of a triangle, on an image of 4 by 2.
    ///
    /// # Arguments
    ///
    /// * `wrap` - How the image goes on out of its borders.
    /// * `corners` - In texture coordinates.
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

    /// The order of the corners does not matter.
    #[test]
    fn a_triangle_shows_the_pixels_in_it() {
        let corners = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        assert_eq!(found(Wrap::Repeat, corners), [0, 1, 2, 4]);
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

    /// The strip is a quarter of the image wide. All that it shows is found in one image along it.
    #[test]
    fn a_long_strip_is_only_followed_along_one_image() {
        const SIDE: u32 = 64;
        for (wrap, images) in [(Wrap::Repeat, 1), (Wrap::Mirror, 2)] {
            let cover = Cover {
                size: UVec2::splat(SIDE),
                wrap: [wrap; 2],
            };
            let corners = [[0.0, 0.0], [100.0, 0.0], [0.0, 0.25]].map(Vec2::from);
            let strips = [corners, corners.map(|corner| corner.yx())];
            for (strip, is_tall) in strips.into_iter().zip([false, true]) {
                let mut found = Vec::new();
                cover.visit(&UvTriangle(strip), |index, weights| {
                    let [a, b, c] = strip;
                    let uv = a * weights.x + b * weights.y + c * weights.z;
                    let place = cover.point(uv).as_uvec2();
                    let pixel = UVec2::new(index % SIDE, index / SIDE);
                    assert!(place.as_ivec2().distance_squared(pixel.as_ivec2()) <= 2);
                    found.push(index);
                });
                let most = SIDE * SIDE / 4 * images;
                assert!(found.len() as u32 <= most, "{} pixels", found.len());
                found.sort_unstable();
                found.dedup();
                let is_shown = |index: &u32| match is_tall {
                    true => index % SIDE < SIDE / 4,
                    false => index / SIDE < SIDE / 4,
                };
                let shown: Vec<_> = (0..SIDE * SIDE).filter(is_shown).collect();
                assert_eq!(found, shown);
            }
        }
    }

    /// When the image does not go on, only the pixels right after the border count.
    #[test]
    fn an_image_goes_on_out_of_its_borders() {
        let corners = [[-1.0, 0.0], [0.0, 0.0], [-1.0, 1.0]];
        assert_eq!(found(Wrap::Repeat, corners), [0, 1, 2, 4]);
        assert_eq!(found(Wrap::Mirror, corners), [1, 2, 3, 7]);
        assert_eq!(
            found(Wrap::Clamp, [[1.0, 0.0], [90.0, 0.0], [1.0, 90.0]]),
            [3, 7, 7]
        );
    }

    #[test]
    fn a_mirrored_image_turns_the_inside_of_its_pixels_too() {
        let cover = Cover {
            size: UVec2::splat(8),
            wrap: [Wrap::Mirror, Wrap::Repeat],
        };
        for (place, expected) in [(8.9, 7.1), (-0.8, 0.8), (3.2, 3.2), (17.3, 1.3)] {
            let point = cover.point(Vec2::new(place, 8.9) / 8.0);
            let expected = Vec2::new(expected, 0.9);
            assert!(point.distance(expected) < 1e-4, "{place}: {point}");
        }
    }

    /// The thin one is long enough to have a large area.
    #[test]
    fn only_a_triangle_that_is_wide_everywhere_shows_the_whole_image() {
        let is_whole = |wrap, corners: [[f32; 2]; 3]| {
            let cover = Cover {
                size: UVec2::splat(64),
                wrap: [Wrap::Repeat, wrap],
            };
            cover.is_whole(&UvTriangle(corners.map(Vec2::from)))
        };
        let thin = [[0.0, 0.0], [500.0, 0.0], [0.0, 0.1]];
        let large = [[0.0, 0.0], [90.0, 0.0], [0.0, 90.0]];
        let narrow = [[0.0, 0.0], [90.0, 0.0], [0.0, 2.5]];
        assert!(!is_whole(Wrap::Repeat, thin));
        assert!(is_whole(Wrap::Repeat, large) && is_whole(Wrap::Mirror, large));
        assert!(!is_whole(Wrap::Clamp, large));
        assert!(is_whole(Wrap::Repeat, narrow) && !is_whole(Wrap::Mirror, narrow));
    }
}
