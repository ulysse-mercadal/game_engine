use crate::{Canvas, Dab, Pixels, Touched};
use glam::{UVec2, Vec2};

/// An image shown flat. A brush that is smaller than a pixel still paints the one under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatCanvas {
    pub size: UVec2,
    /// Where its top left is on the screen.
    pub origin: Vec2,
    /// Points for a pixel of the image.
    pub scale: f32,
}

impl FlatCanvas {
    /// The point of the image at a place of the screen, in pixels.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    fn to_image(self, place: Vec2) -> Vec2 {
        (place - self.origin) / self.scale
    }
}

impl Canvas for FlatCanvas {
    fn touch(&self, dab: &Dab, found: &mut dyn FnMut(Touched)) -> u64 {
        let [low, high] = [-dab.radius, dab.radius].map(|by| self.to_image(dab.center + by));
        let low = low.floor().max(Vec2::ZERO).as_uvec2();
        let high = high.ceil().max(Vec2::ZERO).as_uvec2().min(self.size);
        let mut touch = |x, y, place| {
            let index = y * self.size.x + x;
            let distance = dab.distance(place);
            let is_under = self.to_image(dab.center).floor() == Vec2::new(x as f32, y as f32);
            if let Some(distance) = distance.or(is_under.then_some(0.0)) {
                found(Touched {
                    index,
                    place,
                    distance,
                    visibility: 1.0,
                });
            }
        };
        for y in low.y..high.y {
            for x in low.x..high.x {
                let center = UVec2::new(x, y).as_vec2() + 0.5;
                touch(x, y, self.origin + center * self.scale);
            }
        }
        let area = high.saturating_sub(low);
        u64::from(area.x) * u64::from(area.y)
    }

    fn at(&self, place: Vec2) -> Option<Vec2> {
        let point = self.to_image(place);
        let is_inside = point.cmpge(Vec2::ZERO).all() && point.cmplt(self.size.as_vec2()).all();
        is_inside.then_some(point)
    }

    /// Those with a color close to the one of the start, without a gap.
    fn area(&self, start: Vec2, pixels: &Pixels, tolerance: f32) -> Vec<u32> {
        let start = start.as_uvec2().min(self.size - 1);
        let wanted = pixels.get(pixels.index(start));
        let is_like = |index| (pixels.get(index) - wanted).abs().max_element() <= tolerance;
        let mut is_known = vec![false; (self.size.x * self.size.y) as usize];
        let mut waiting = vec![start];
        let mut area = Vec::new();
        while let Some(pixel) = waiting.pop() {
            let index = pixels.index(pixel);
            if std::mem::replace(&mut is_known[index as usize], true) || !is_like(index) {
                continue;
            }
            area.push(index);
            let UVec2 { x, y } = pixel;
            let sides = [
                (x > 0).then(|| UVec2::new(x - 1, y)),
                (x + 1 < self.size.x).then(|| UVec2::new(x + 1, y)),
                (y > 0).then(|| UVec2::new(x, y - 1)),
                (y + 1 < self.size.y).then(|| UVec2::new(x, y + 1)),
            ];
            waiting.extend(sides.into_iter().flatten());
        }
        area
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: FlatCanvas = FlatCanvas {
        size: UVec2::new(8, 4),
        origin: Vec2::new(100.0, 50.0),
        scale: 10.0,
    };

    /// The pixels under a brush, in order.
    ///
    /// # Arguments
    ///
    /// * `center` - On the screen.
    /// * `radius` - In points of the screen.
    fn touched(center: Vec2, radius: f32) -> Vec<u32> {
        let mut found = Vec::new();
        CANVAS.touch(&Dab { center, radius }, &mut |it| found.push(it.index));
        found
    }

    /// A small brush between the centers of the pixels paints one.
    #[test]
    fn the_brush_touches_what_is_under_it() {
        assert_eq!(touched(Vec2::new(125.0, 65.0), 11.0), [2, 9, 10, 11, 18]);
        assert_eq!(touched(Vec2::new(100.0, 50.0), 8.0), [0]);
        assert!(touched(Vec2::new(500.0, 50.0), 8.0).is_empty());
        assert_eq!(touched(Vec2::new(121.0, 61.0), 1.0), [10]);
        assert_eq!(CANVAS.at(Vec2::new(121.0, 61.0)), Some(Vec2::new(2.1, 1.1)));
        assert_eq!(CANVAS.at(Vec2::new(99.0, 61.0)), None);
    }

    /// One column has a slightly different color, and another one is far from it.
    #[test]
    fn an_area_stops_at_another_color() {
        let mut bytes = [10, 10, 10, 255].repeat(32);
        for y in 0..4 {
            bytes[(y * 8 + 2) * 4] = 13;
            bytes[(y * 8 + 5) * 4] = 200;
        }
        let pixels = Pixels::new([8, 4], bytes);
        let count = |tolerance| CANVAS.area(Vec2::ZERO, &pixels, tolerance).len();
        assert_eq!(count(0.0), 8);
        assert_eq!(count(0.02), 20);
        assert_eq!(count(1.0), 32);
    }
}
