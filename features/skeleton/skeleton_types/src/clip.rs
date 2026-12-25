use crate::PartialPlace;
use glam::{Quat, Vec3};

/// A movement of several bones, such as "walk". Any model whose bones have these names can play
/// it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    /// How long it lasts.
    pub seconds: f32,
    pub tracks: Vec<Track>,
}

engine_api::asset!(Clip, "skeleton.clip");

/// The movement of one bone. What has no key stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// Name of the [`Bone`](crate::Bone).
    pub bone: String,
    pub translation: Option<Values<Vec3>>,
    pub rotation: Option<Values<Quat>>,
    pub scale: Option<Values<Vec3>>,
}

/// A value that changes with time.
#[derive(Clone, Debug, PartialEq)]
pub struct Values<T> {
    /// In seconds, sorted. There is at least one.
    seconds: Vec<f32>,
    moves: Moves<T>,
}

/// How to go from a key to the next one.
#[derive(Clone, Debug, PartialEq)]
pub enum Moves<T> {
    /// Stays, then jumps.
    Step(Vec<T>),
    /// At a constant speed.
    Linear(Vec<T>),
    /// For each key: the slope before, the value, and the slope after, by second.
    Smooth(Vec<[T; 3]>),
}

/// What tracks can hold.
pub trait Pose: Copy {
    /// A value between this one and another.
    ///
    /// # Arguments
    ///
    /// * `other` - The other value.
    /// * `ratio` - How far to go, 0 for this value and 1 for the other.
    fn mix(self, other: Self, ratio: f32) -> Self;

    /// Adds values multiplied by numbers.
    ///
    /// # Arguments
    ///
    /// * `parts` - The values with their numbers.
    fn sum(parts: [(Self, f32); 4]) -> Self;
}

impl Pose for Vec3 {
    fn mix(self, other: Self, ratio: f32) -> Self {
        self.lerp(other, ratio)
    }

    fn sum(parts: [(Self, f32); 4]) -> Self {
        parts
            .into_iter()
            .map(|(value, factor)| value * factor)
            .sum()
    }
}

impl Pose for Quat {
    /// By the shortest way.
    fn mix(self, other: Self, ratio: f32) -> Self {
        self.slerp(other, ratio)
    }

    fn sum(parts: [(Self, f32); 4]) -> Self {
        let parts = parts.into_iter().map(|(value, factor)| value * factor);
        let sum = parts.fold(Self::from_xyzw(0.0, 0.0, 0.0, 0.0), |sum, part| sum + part);
        match sum.length_squared() > 0.0 {
            true => sum.normalize(),
            false => Self::IDENTITY,
        }
    }
}

impl<T: Pose> Values<T> {
    /// Values that change with time. `None` without any key, with a different number of
    /// moments and values, or with moments that are not finite or not sorted.
    ///
    /// # Arguments
    ///
    /// * `seconds` - The moment of each key.
    /// * `moves` - The value of each key, and how to go to the next one.
    pub fn new(seconds: Vec<f32>, moves: Moves<T>) -> Option<Self> {
        let count = match &moves {
            Moves::Step(values) | Moves::Linear(values) => values.len(),
            Moves::Smooth(values) => values.len(),
        };
        let is_sorted = seconds.is_sorted() && seconds.iter().all(|it| it.is_finite());
        let is_valid = count > 0 && count == seconds.len() && is_sorted;
        is_valid.then_some(Self { seconds, moves })
    }

    /// The moments of the keys, in seconds.
    pub fn seconds(&self) -> &[f32] {
        &self.seconds
    }

    /// The value at a moment. Before the first key and after the last one, it does not
    /// move.
    ///
    /// # Arguments
    ///
    /// * `seconds` - The moment.
    pub fn at(&self, seconds: f32) -> T {
        let next = self.seconds.partition_point(|key| *key <= seconds);
        let last = self.seconds.len() - 1;
        let (from, to) = (next.saturating_sub(1), next.min(last));
        let length = self.seconds[to] - self.seconds[from];
        let ratio = match length > 0.0 {
            true => (seconds - self.seconds[from]) / length,
            false => 0.0,
        };
        match &self.moves {
            Moves::Step(values) => values[from],
            Moves::Linear(values) => values[from].mix(values[to], ratio),
            Moves::Smooth(values) => {
                let ([_, start, leaving], [arriving, end, _]) = (values[from], values[to]);
                let (squared, cubed) = (ratio * ratio, ratio * ratio * ratio);
                T::sum([
                    (start, 2.0 * cubed - 3.0 * squared + 1.0),
                    (leaving, (cubed - 2.0 * squared + ratio) * length),
                    (end, 3.0 * squared - 2.0 * cubed),
                    (arriving, (cubed - squared) * length),
                ])
            }
        }
    }
}

impl Track {
    /// Where the bone is at a moment.
    ///
    /// # Arguments
    ///
    /// * `seconds` - Since the start of the clip.
    pub fn at(&self, seconds: f32) -> PartialPlace {
        PartialPlace {
            translation: self.translation.as_ref().map(|it| it.at(seconds)),
            rotation: self.rotation.as_ref().map(|it| it.at(seconds)),
            scale: self.scale.as_ref().map(|it| it.at(seconds)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes 4 meters along X, from 1 to 3 seconds.
    ///
    /// # Arguments
    ///
    /// * `moves` - Tells how to go from a key to the next one.
    fn slide(moves: impl FnOnce(Vec<Vec3>) -> Moves<Vec3>) -> Values<Vec3> {
        let values = vec![Vec3::ZERO, Vec3::X * 4.0];
        Values::new(vec![1.0, 3.0], moves(values)).unwrap()
    }

    /// The slopes of the smooth values are those of a straight line.
    #[test]
    fn values_go_from_a_key_to_the_next_one() {
        let at = |values: &Values<Vec3>| [0.0, 1.0, 1.5, 3.0, 9.0].map(|it| values.at(it).x);
        assert_eq!(at(&slide(Moves::Linear)), [0.0, 0.0, 1.0, 4.0, 4.0]);
        assert_eq!(at(&slide(Moves::Step)), [0.0, 0.0, 0.0, 4.0, 4.0]);
        let slope = Vec3::X * 2.0;
        let smooth = |values: Vec<Vec3>| {
            Moves::Smooth(values.into_iter().map(|it| [slope, it, slope]).collect())
        };
        assert_eq!(at(&slide(smooth)), [0.0, 0.0, 1.0, 4.0, 4.0]);
    }

    #[test]
    fn broken_keys_are_refused() {
        let values = |count| Moves::Linear(vec![Vec3::ZERO; count]);
        assert_eq!(Values::new(vec![], values(0)), None);
        assert_eq!(Values::new(vec![0.0], values(2)), None);
        assert_eq!(Values::new(vec![1.0, 0.0], values(2)), None);
        assert_eq!(Values::new(vec![0.0, f32::NAN], values(2)), None);
    }
}
