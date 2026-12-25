use glam::Vec3;

/// Points, prepared to find the closest one to a place.
pub struct Nearest {
    /// Each half of a range is on one side of its middle, along an axis that changes with the
    /// depth.
    points: Vec<(Vec3, u32)>,
}

/// The square of how far a point is, and its number.
type Found = (f32, u32);

impl Nearest {
    /// Sorts points to find the closest ones quickly.
    ///
    /// # Arguments
    ///
    /// * `points` - The points, each with a number.
    pub fn new(mut points: Vec<(Vec3, u32)>) -> Self {
        sort(&mut points, 0);
        Self { points }
    }

    /// How far the closest point is. Infinite if none is closer than `longest`.
    ///
    /// # Arguments
    ///
    /// * `place` - Where to measure from.
    /// * `longest` - How far to look.
    pub fn distance(&self, place: Vec3, longest: f32) -> f32 {
        let closest = self.closest(place, longest);
        closest.map_or(f32::INFINITY, |(distance, _)| distance.sqrt())
    }

    /// The number of the closest point, the lowest one if several are as close. `None` if none is
    /// near enough.
    ///
    /// # Arguments
    ///
    /// * `place` - Where to look from.
    /// * `longest` - How far to look.
    pub fn find(&self, place: Vec3, longest: f32) -> Option<u32> {
        self.closest(place, longest).map(|(_, number)| number)
    }

    /// The closest point, if one is near enough.
    ///
    /// # Arguments
    ///
    /// * `place` - Where to look from.
    /// * `longest` - How far to look.
    fn closest(&self, place: Vec3, longest: f32) -> Option<Found> {
        let start = (longest * longest, u32::MAX);
        let mut best = start;
        search(&self.points, 0, place, &mut best);
        (best != start).then_some(best)
    }
}

/// Puts the middle point of an axis in the middle of the list, the lower ones before
/// and the higher ones after, then does the same with each half on the next axis.
///
/// # Arguments
///
/// * `points` - The points to sort.
/// * `axis` - The axis to start with, 0 for X.
fn sort(points: &mut [(Vec3, u32)], axis: usize) {
    if points.len() < 2 {
        return;
    }
    let middle = points.len() / 2;
    points.select_nth_unstable_by(middle, |a, b| a.0[axis].total_cmp(&b.0[axis]));
    let (low, high) = points.split_at_mut(middle);
    sort(low, (axis + 1) % 3);
    sort(&mut high[1..], (axis + 1) % 3);
}

/// Looks for a point that is closer than `best`.
///
/// # Arguments
///
/// * `points` - Points that [`sort`] sorted.
/// * `axis` - The axis that they were first sorted along.
/// * `place` - Where to measure from.
/// * `best` - The closest one until now.
fn search(points: &[(Vec3, u32)], axis: usize, place: Vec3, best: &mut Found) {
    if points.is_empty() {
        return;
    }
    let middle = points.len() / 2;
    let (point, number) = points[middle];
    let found = (point.distance_squared(place), number);
    if found < *best {
        *best = found;
    }
    let from_middle = place[axis] - point[axis];
    let (low, high) = (&points[..middle], &points[middle + 1..]);
    let (near, far) = if from_middle < 0.0 {
        (low, high)
    } else {
        (high, low)
    };
    search(near, (axis + 1) % 3, place, best);
    if from_middle * from_middle <= best.0 {
        search(far, (axis + 1) % 3, place, best);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closest_point_is_found() {
        let at = |index: u32| {
            let part = |step: u32| (index * step % 101) as f32 / 101.0;
            Vec3::new(part(17), part(29), part(53))
        };
        let points: Vec<_> = (0..90).map(at).collect();
        let nearest = Nearest::new(points.iter().copied().zip(0..).collect());
        for place in (90..200).map(|index| at(index * 7) * 1.5) {
            let distances = points.iter().map(|point| point.distance(place));
            let expected = distances.fold(f32::INFINITY, f32::min);
            assert!((nearest.distance(place, 10.0) - expected).abs() < 1e-6);
            let none = nearest.distance(place, expected * 0.9 - 1e-6);
            assert!(none.is_infinite() || expected < 1e-5);
            let found = nearest.find(place, 10.0).unwrap();
            let first = points
                .iter()
                .position(|point| point.distance(place) <= expected);
            assert_eq!(Some(found as usize), first);
        }
        assert_eq!(
            Nearest::new(Vec::new()).distance(Vec3::ZERO, 1.0),
            f32::INFINITY
        );
    }
}
