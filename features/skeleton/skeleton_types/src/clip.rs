use bevy_reflect::Reflect;
use engine_api::ecs::Component;
use glam::{Quat, Vec3};
use scene_types::Transform;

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
    fn mix(self, other: Self, ratio: f32) -> Self;
    /// Adds values multiplied by numbers.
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
    /// `None` without any key, with a different number of moments and values, or with moments
    /// that are not sorted.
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

    /// Before the first key and after the last one, it does not move.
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
    /// Where the bone goes, from where it is.
    pub fn apply(&self, seconds: f32, mut place: Transform) -> Transform {
        if let Some(values) = &self.translation {
            place.translation = values.at(seconds);
        }
        if let Some(values) = &self.rotation {
            place.rotation = values.at(seconds);
        }
        if let Some(values) = &self.scale {
            place.scale = values.at(seconds);
        }
        place
    }
}

/// Moves the bones below the entity along with a clip.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "skeleton.clip_player")]
pub struct ClipPlayer {
    /// Name of the [`Clip`].
    pub clip: String,
    pub is_playing: bool,
    /// Starts again at the end, or stays on the last moment.
    pub repeats: bool,
    /// Goes backwards below 0.
    pub speed: f32,
    /// Since the start of the clip. It is not saved: a game starts from 0.
    #[reflect(ignore)]
    pub seconds: f32,
}

impl Default for ClipPlayer {
    fn default() -> Self {
        Self {
            clip: String::new(),
            is_playing: true,
            repeats: true,
            speed: 1.0,
            seconds: 0.0,
        }
    }
}

impl ClipPlayer {
    /// The moment to show in a clip that lasts `length`.
    pub fn moment(&self, seconds: f32, length: f32) -> f32 {
        match self.repeats && length > 0.0 {
            true => seconds.rem_euclid(length),
            // Backwards, it starts from the end.
            false if self.speed < 0.0 => (length + seconds).clamp(0.0, length.max(0.0)),
            false => seconds.clamp(0.0, length.max(0.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slide(moves: impl FnOnce(Vec<Vec3>) -> Moves<Vec3>) -> Values<Vec3> {
        let values = vec![Vec3::ZERO, Vec3::X * 4.0];
        Values::new(vec![1.0, 3.0], moves(values)).unwrap()
    }

    #[test]
    fn values_go_from_a_key_to_the_next_one() {
        let at = |values: &Values<Vec3>| [0.0, 1.0, 1.5, 3.0, 9.0].map(|it| values.at(it).x);
        assert_eq!(at(&slide(Moves::Linear)), [0.0, 0.0, 1.0, 4.0, 4.0]);
        assert_eq!(at(&slide(Moves::Step)), [0.0, 0.0, 0.0, 4.0, 4.0]);
        // These slopes are those of a straight line.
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

    #[test]
    fn a_clip_repeats_or_stops() {
        let mut player = ClipPlayer::default();
        assert_eq!(player.moment(2.5, 2.0), 0.5);
        assert_eq!(player.moment(-0.5, 2.0), 1.5);
        player.repeats = false;
        assert_eq!(player.moment(2.5, 2.0), 2.0);
        assert_eq!(player.moment(1.0, 0.0), 0.0);
        player.speed = -1.0;
        assert_eq!(
            [0.0, -0.5, -9.0].map(|it| player.moment(it, 2.0)),
            [2.0, 1.5, 0.0]
        );
    }
}
