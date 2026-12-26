use glam::Vec3;

/// How many points stand for each part of a round line.
const FINE: usize = 16;

/// A line that goes through points.
#[derive(Clone, Debug)]
pub struct Curve {
    points: Vec<Vec3>,
    /// How far each point is from the first one along straight lines, then the whole length.
    distances: Vec<f32>,
    is_closed: bool,
    /// Whether it turns little by little, instead of at the points.
    is_round: bool,
    /// How many of the points there are for each one that the line was made with.
    fineness: usize,
}

/// What is between two points of a line.
struct Part {
    ends: [Vec3; 2],
    /// Where the line goes at both ends, if it is round.
    slopes: Option<[Vec3; 2]>,
}

impl Part {
    /// Where one of its points is.
    ///
    /// # Arguments
    ///
    /// * `along` - How far it is, from 0 to 1.
    fn at(&self, along: f32) -> Vec3 {
        let [start, end] = self.ends;
        let Some(slopes) = self.slopes else {
            return start.lerp(end, along);
        };
        let rest = 1.0 - along;
        start * (rest * rest * (1.0 + 2.0 * along))
            + slopes[0] * (rest * rest * along)
            + end * (along * along * (3.0 - 2.0 * along))
            - slopes[1] * (along * along * rest)
    }
}

impl Curve {
    /// A line through points.
    ///
    /// # Arguments
    ///
    /// * `points` - The points in order, at least one.
    /// * `is_closed` - Whether it comes back to the first point.
    /// * `is_round` - Whether it turns little by little, instead of at the points.
    pub fn new(points: Vec<Vec3>, is_closed: bool, is_round: bool) -> Self {
        let next = points.iter().cycle().skip(1);
        let count = points.len() - usize::from(!is_closed);
        let mut distances = vec![0.0];
        let mut far = 0.0;
        for (a, b) in points.iter().zip(next).take(count) {
            far += a.distance(*b);
            distances.push(far);
        }
        Self {
            points,
            distances,
            is_closed,
            is_round,
            fineness: 1,
        }
    }

    /// The same line, whose distances follow how it turns.
    pub fn measured(&self) -> Self {
        if !self.is_round {
            return self.clone();
        }
        let parts = 0..self.distances.len() - 1;
        let points = parts.flat_map(|part| {
            let part = self.part(part);
            (0..FINE).map(move |step| part.at(step as f32 / FINE as f32))
        });
        let last = self.points.last().filter(|_| !self.is_closed);
        let points = points.chain(last.copied()).collect();
        Self {
            fineness: FINE,
            ..Self::new(points, self.is_closed, false)
        }
    }

    /// How far one of the points is from the first one, along the line.
    ///
    /// # Arguments
    ///
    /// * `point` - The number of the point, among those that the line was made with.
    pub fn distance_to(&self, point: usize) -> f32 {
        self.distances[point * self.fineness]
    }

    /// The whole length.
    pub fn length(&self) -> f32 {
        self.distances[self.distances.len() - 1]
    }

    /// Whether it comes back to the first point.
    pub fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// How far along the whole line one of the points is, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `point` - The number of the point, among those that the line was made with.
    pub fn share_of(&self, point: usize) -> f32 {
        let share = self.distance_to(point) / self.length();
        if share.is_finite() { share } else { 0.0 }
    }

    /// How far along the line a point is between two others, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `start` - The number of the first point.
    /// * `point` - The one of the point.
    /// * `end` - The one of the last point.
    pub fn share(&self, start: usize, point: usize, end: usize) -> f32 {
        let [start, point, end] = [start, point, end].map(|it| self.distance_to(it));
        let share = (point - start) / (end - start);
        if share.is_finite() { share } else { 0.0 }
    }

    /// Where a point of the line is.
    ///
    /// # Arguments
    ///
    /// * `distance` - How far it is from the first point along the line. It goes around a closed
    ///   line as many times as needed.
    pub fn at(&self, distance: f32) -> Vec3 {
        let length = self.length();
        if length <= 0.0 {
            return self.points[0];
        }
        let distance = match self.is_closed {
            true => distance.rem_euclid(length),
            false => distance.clamp(0.0, length),
        };
        let part = self.distances.partition_point(|it| *it <= distance);
        let part = part.clamp(1, self.distances.len() - 1) - 1;
        let [start, end] = [self.distances[part], self.distances[part + 1]];
        let along = (distance - start) / (end - start).max(f32::MIN_POSITIVE);
        self.part(part).at(along)
    }

    /// How far along the line its closest point is, for a line that is straight between its points,
    /// see [`measured`](Self::measured).
    ///
    /// # Arguments
    ///
    /// * `point` - The point to be close to.
    pub fn closest(&self, point: Vec3) -> f32 {
        let parts = 0..self.distances.len() - 1;
        let nearest = parts.map(|part| {
            let [start, end] = self.part(part).ends;
            let along = end - start;
            let share = (point - start).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
            let share = share.clamp(0.0, 1.0);
            let [from, to] = [self.distances[part], self.distances[part + 1]];
            let gap = point.distance_squared(start.lerp(end, share));
            (gap, from + (to - from) * share)
        });
        let nearest = nearest.min_by(|(a, _), (b, _)| a.total_cmp(b));
        nearest.map_or(0.0, |(_, distance)| distance)
    }

    /// What is between two points of the line.
    ///
    /// # Arguments
    ///
    /// * `part` - The number of the first of both.
    fn part(&self, part: usize) -> Part {
        let next = (part + 1) % self.points.len();
        let length = self.distances[part + 1] - self.distances[part];
        let slopes = || [part, next].map(|point| self.slope(point) * length);
        Part {
            ends: [part, next].map(|point| self.points[point]),
            slopes: self.is_round.then(slopes),
        }
    }

    /// Where a round line goes at one of its points.
    ///
    /// # Arguments
    ///
    /// * `point` - The number of the point.
    fn slope(&self, point: usize) -> Vec3 {
        let count = self.points.len();
        let after = (self.is_closed || point + 1 < count).then(|| self.side(point));
        let before = match (point, self.is_closed) {
            (0, false) => None,
            _ => Some(self.side((point + count - 1) % count)),
        };
        match (before, after) {
            (Some((before, short)), Some((after, long))) if short + long > 0.0 => {
                (before * long + after * short) / (short + long)
            }
            (Some((side, _)), _) | (None, Some((side, _))) => side,
            (None, None) => Vec3::ZERO,
        }
    }

    /// The direction from a point to the next one, with how far it is.
    ///
    /// # Arguments
    ///
    /// * `point` - The number of the point.
    fn side(&self, point: usize) -> (Vec3, f32) {
        let next = self.points[(point + 1) % self.points.len()];
        let side = next - self.points[point];
        (side.normalize_or_zero(), side.length())
    }
}
