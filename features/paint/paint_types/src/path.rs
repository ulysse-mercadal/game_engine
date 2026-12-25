use glam::Vec2;

/// Where a brush leaves marks while the mouse moves: always as far from each other, however fast
/// it goes.
#[derive(Clone, Debug, Default)]
pub struct BrushPath {
    last: Option<Vec2>,
    /// How far the brush went since the last mark.
    traveled: f32,
}

/// One mark of a brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub center: Vec2,
    /// From the mark before. Zero for the first one.
    pub motion: Vec2,
}

impl BrushPath {
    /// The marks to leave until a place. The first place always has one. The brush may have been
    /// larger before, so the next mark may be due at once.
    ///
    /// # Arguments
    ///
    /// * `place` - where the mouse is now
    /// * `step` - the distance between two marks, at least one point
    pub fn go_to(&mut self, place: Vec2, step: f32) -> Vec<Mark> {
        let Some(last) = self.last.replace(place) else {
            return vec![Mark {
                center: place,
                motion: Vec2::ZERO,
            }];
        };
        let step = step.max(1.0);
        let length = last.distance(place);
        let direction = (place - last).normalize_or_zero();
        let first = (step - self.traveled).max(0.0);
        if first > length {
            self.traveled = length - (first - step);
            return Vec::new();
        }
        let count = ((length - first) / step) as usize + 1;
        let place = |index: usize| first + index as f32 * step;
        self.traveled = (length - place(count - 1)).max(0.0);
        let marks = (0..count).map(|index| Mark {
            center: last + direction * place(index),
            motion: direction * step,
        });
        marks.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far along X the marks are.
    ///
    /// # Arguments
    ///
    /// * `path` - what the brush did before
    /// * `x` - where it goes
    /// * `step` - the distance between two marks
    fn marks(path: &mut BrushPath, x: f32, step: f32) -> Vec<f32> {
        let marks = path.go_to(Vec2::X * x, step).into_iter();
        marks.map(|mark| mark.center.x).collect()
    }

    #[test]
    fn marks_do_not_depend_on_the_speed() {
        let mut fast = BrushPath::default();
        assert_eq!(marks(&mut fast, 0.0, 4.0), [0.0]);
        assert_eq!(marks(&mut fast, 10.0, 4.0), [4.0, 8.0]);
        let mut slow = BrushPath::default();
        let all = [0.0, 3.0, 5.0, 7.0, 10.0];
        let all: Vec<_> = all.iter().flat_map(|x| marks(&mut slow, *x, 4.0)).collect();
        assert_eq!(all, [0.0, 4.0, 8.0]);
    }

    #[test]
    fn the_marks_of_a_place_that_is_far_away_have_an_end() {
        let mut path = BrushPath::default();
        marks(&mut path, 0.0, 1.0);
        assert_eq!(marks(&mut path, 3e7, 1.0).len(), 30_000_001);
    }

    #[test]
    fn a_brush_can_shrink_without_moving() {
        let mut path = BrushPath::default();
        marks(&mut path, 0.0, 10.0);
        marks(&mut path, 9.0, 10.0);
        assert_eq!(marks(&mut path, 9.0, 2.0), [9.0]);
        assert_eq!(marks(&mut path, 11.0, 2.0), [11.0]);
    }
}
