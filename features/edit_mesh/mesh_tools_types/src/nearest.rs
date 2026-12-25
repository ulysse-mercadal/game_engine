use glam::Vec3;

/// Points, prepared to find the closest one to a place.
pub struct Nearest {
    /// Each half of a range is on one side of its middle, along an axis that changes with the
    /// depth.
    points: Vec<Vec3>,
}

impl Nearest {
    /// Sorts points to find the closest ones quickly.
    ///
    /// # Arguments
    ///
    /// * `points` - The points.
    pub fn new(mut points: Vec<Vec3>) -> Self {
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
        let mut best = longest * longest;
        let is_found = search(&self.points, 0, place, &mut best);
        if is_found { best.sqrt() } else { f32::INFINITY }
    }
}

/// Puts the middle point of an axis in the middle of the list, the lower ones before
/// and the higher ones after, then does the same with each half on the next axis.
///
/// # Arguments
///
/// * `points` - The points to sort.
/// * `axis` - The axis to start with, 0 for X.
fn sort(points: &mut [Vec3], axis: usize) {
    if points.len() < 2 {
        return;
    }
    let middle = points.len() / 2;
    points.select_nth_unstable_by(middle, |a, b| a[axis].total_cmp(&b[axis]));
    let (low, high) = points.split_at_mut(middle);
    sort(low, (axis + 1) % 3);
    sort(&mut high[1..], (axis + 1) % 3);
}

/// Looks for the closest point, and returns whether it found one closer than `best`.
///
/// # Arguments
///
/// * `points` - Points that [`sort`] sorted.
/// * `axis` - The axis that they were first sorted along.
/// * `place` - Where to measure from.
/// * `best` - The square of the smallest distance until now. It is lowered when a closer point is found.
fn search(points: &[Vec3], axis: usize, place: Vec3, best: &mut f32) -> bool {
    if points.is_empty() {
        return false;
    }
    let middle = points.len() / 2;
    let point = points[middle];
    let distance = point.distance_squared(place);
    let mut is_found = distance < *best;
    *best = best.min(distance);
    let from_middle = place[axis] - point[axis];
    let (low, high) = (&points[..middle], &points[middle + 1..]);
    let (near, far) = if from_middle < 0.0 {
        (low, high)
    } else {
        (high, low)
    };
    is_found |= search(near, (axis + 1) % 3, place, best);
    if from_middle * from_middle < *best {
        is_found |= search(far, (axis + 1) % 3, place, best);
    }
    is_found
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
        let nearest = Nearest::new(points.clone());
        for place in (90..200).map(|index| at(index * 7) * 1.5) {
            let distances = points.iter().map(|point| point.distance(place));
            let expected = distances.fold(f32::INFINITY, f32::min);
            assert!((nearest.distance(place, 10.0) - expected).abs() < 1e-6);
            assert_eq!(nearest.distance(place, expected * 0.9), f32::INFINITY);
        }
        assert_eq!(
            Nearest::new(Vec::new()).distance(Vec3::ZERO, 1.0),
            f32::INFINITY
        );
    }
}
