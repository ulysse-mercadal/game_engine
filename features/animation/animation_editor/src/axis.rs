//! Places numbers along a side of an area.

use std::ops::RangeInclusive;

/// Which numbers are in view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// The number at the start of the area.
    pub start: f32,
    /// How many points a unit takes.
    pub scale: f32,
}

/// Points per unit, at most and at least.
const SCALES: [f32; 2] = [1e-5, 1e5];
/// Part of the area that stays empty on each side of what is shown whole.
const MARGIN: f32 = 0.06;

impl Axis {
    /// The place of a number, in points from the start of the area.
    ///
    /// # Arguments
    ///
    /// * `number` - The number.
    pub fn place(&self, number: f32) -> f32 {
        (number - self.start) * self.scale
    }

    /// The number at a place.
    ///
    /// # Arguments
    ///
    /// * `place` - The place, in points from the start of the area.
    pub fn number(&self, place: f32) -> f32 {
        self.start + place / self.scale
    }

    /// Follows what is held at a place, once it moved.
    ///
    /// # Arguments
    ///
    /// * `moved` - How far it moved, in points.
    pub fn pan(&mut self, moved: f32) {
        self.start -= moved / self.scale;
    }

    /// Gets closer to what is at a place, or farther. This place does not move.
    ///
    /// # Arguments
    ///
    /// * `place` - The place, in points from the start of the area.
    /// * `factor` - How many times closer. Below 1, it gets farther.
    pub fn zoom(&mut self, place: f32, factor: f32) {
        let fixed = self.number(place);
        self.scale = (self.scale * factor).clamp(SCALES[0], SCALES[1]);
        self.start = fixed - place / self.scale;
    }

    /// Shows a whole range in an area, with some room around it.
    ///
    /// # Arguments
    ///
    /// * `range` - The numbers to show.
    /// * `smallest` - The least that is shown. A smaller range has more room around it.
    /// * `length` - The length of the area, in points.
    pub fn fit(range: RangeInclusive<f32>, smallest: f32, length: f32) -> Self {
        let middle = (range.start() + range.end()) / 2.0;
        let shown = (range.end() - range.start()).max(smallest);
        let shown = shown * (1.0 + 2.0 * MARGIN);
        Self {
            start: middle - shown / 2.0,
            scale: (length.max(1.0) / shown).clamp(SCALES[0], SCALES[1]),
        }
    }

    /// Round numbers to write along an area, and how far each is from the next one.
    ///
    /// # Arguments
    ///
    /// * `length` - The length of the area, in points.
    /// * `gap` - How far apart they are at least, in points.
    /// * `smallest` - The smallest difference between two of them.
    pub fn marks(&self, length: f32, gap: f32, smallest: f32) -> (impl Iterator<Item = f32>, f32) {
        let step = round_step(gap / self.scale).max(smallest);
        let first = (self.start / step).ceil();
        let count = (length / (step * self.scale)).ceil().max(0.0) as usize;
        let marks = (0..=count).map(move |index| (first + index as f32) * step);
        (marks, step)
    }
}

/// The first of 1, 2, 5, 10, 20 and so on that is large enough.
///
/// # Arguments
///
/// * `wanted` - The number to reach.
fn round_step(wanted: f32) -> f32 {
    let power = 10_f32.powf(wanted.max(f32::MIN_POSITIVE).log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0].map(|step| step * power);
    let found = steps.into_iter().find(|step| *step >= wanted * 0.999);
    found.unwrap_or(steps[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_under_the_mouse_stays_there() {
        let mut axis = Axis {
            start: 10.0,
            scale: 4.0,
        };
        assert_eq!((axis.place(20.0), axis.number(40.0)), (40.0, 20.0));
        axis.zoom(40.0, 2.0);
        assert_eq!((axis.scale, axis.number(40.0)), (8.0, 20.0));
        axis.pan(16.0);
        assert_eq!(axis.number(56.0), 20.0);
    }

    #[test]
    fn a_whole_range_is_shown() {
        let axis = Axis::fit(0.0..=100.0, 1.0, 500.0);
        assert!(axis.place(0.0) > 0.0 && axis.place(100.0) < 500.0);
        let single = Axis::fit(3.0..=3.0, 2.0, 100.0);
        assert!((single.place(3.0) - 50.0).abs() < 1e-3);
    }

    /// Even when they are far apart, a frame is not cut into parts.
    #[test]
    fn marks_are_round_and_do_not_touch() {
        let axis = Axis {
            start: -3.0,
            scale: 7.0,
        };
        let (marks, step) = axis.marks(100.0, 30.0, 1.0);
        assert_eq!(step, 5.0);
        assert_eq!(marks.take(3).collect::<Vec<_>>(), [0.0, 5.0, 10.0]);
        let near = Axis {
            start: 0.0,
            scale: 400.0,
        };
        assert_eq!(near.marks(100.0, 30.0, 1.0).1, 1.0);
        assert!((near.marks(100.0, 30.0, 0.0).1 - 0.1).abs() < 1e-6);
    }
}
