use paint_editor_types::RADIUS;
use std::ops::RangeInclusive;

/// The sizes that a brush can have in the scene, in meters.
pub const METERS: RangeInclusive<f32> = 0.0001..=1000.0;

/// The size of a brush, that is its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrushSize {
    /// On the screen.
    pub points: f32,
    /// In the scene.
    pub meters: f32,
    /// Whether the size in the scene counts: the brush then looks smaller when it is further.
    pub is_in_scene: bool,
}

impl Default for BrushSize {
    fn default() -> Self {
        Self {
            points: 50.0,
            meters: 0.1,
            is_in_scene: false,
        }
    }
}

impl BrushSize {
    /// The size in the scene.
    ///
    /// # Arguments
    ///
    /// * `point` - The length of one point of the screen there.
    pub fn in_scene(&self, point: f32) -> f32 {
        if self.is_in_scene {
            self.meters
        } else {
            self.points * point
        }
    }

    /// The size on the screen.
    ///
    /// # Arguments
    ///
    /// * `point` - The length of one point of the screen there.
    pub fn on_screen(&self, point: f32) -> f32 {
        if self.is_in_scene {
            self.meters / point
        } else {
            self.points
        }
    }

    /// Makes the brush larger or smaller.
    ///
    /// # Arguments
    ///
    /// * `factor` - How many times larger.
    pub fn grow(&mut self, factor: f32) {
        let (size, limits) = match self.is_in_scene {
            true => (&mut self.meters, METERS),
            false => (&mut self.points, RADIUS),
        };
        *size = (*size * factor).clamp(*limits.start(), *limits.end());
    }

    /// Changes the size that counts to one on the screen.
    ///
    /// # Arguments
    ///
    /// * `points` - The size.
    /// * `point` - The length of one point of the screen there.
    pub fn set_on_screen(&mut self, points: f32, point: f32) {
        if self.is_in_scene {
            self.meters = (points * point).clamp(*METERS.start(), *METERS.end());
        } else {
            self.points = points;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_of_the_sizes_depends_on_the_distance() {
        let screen = BrushSize::default();
        assert_eq!([screen.on_screen(0.01), screen.on_screen(0.5)], [50.0; 2]);
        assert_eq!(screen.in_scene(0.5), 25.0);
        let mut scene = BrushSize {
            is_in_scene: true,
            ..screen
        };
        assert_eq!([scene.in_scene(0.01), scene.in_scene(0.5)], [0.1; 2]);
        scene.set_on_screen(40.0, 0.5);
        assert_eq!(scene.on_screen(0.5), 40.0);
        assert_eq!(scene.in_scene(3.0), 20.0);
        assert_eq!(scene.points, screen.points);
        scene.set_on_screen(1.0, f32::MAX);
        assert_eq!(scene.meters, 1000.0);
    }
}
