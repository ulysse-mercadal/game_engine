use crate::{ClipSample, Mix};
use bevy_reflect::Reflect;
use engine_api::ecs::Component;

/// Moves the bones below the entity along with a clip, and with others over it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "skeleton.clip_player")]
pub struct ClipPlayer {
    /// Name of the [`Clip`](crate::Clip). A game changes it to play another one.
    pub clip: String,
    pub is_playing: bool,
    /// Starts again at the end, or stays on the last moment.
    pub repeats: bool,
    /// Goes backwards below 0.
    pub speed: f32,
    /// How long it takes to go from a clip to the next one, in seconds.
    pub fade: f32,
    /// Each one goes over those before it.
    pub layers: Vec<ClipLayer>,
    /// Since the start of the clip. It is not saved: a game starts from 0.
    #[reflect(ignore)]
    pub seconds: f32,
    #[reflect(ignore)]
    pub fading: Fading,
}

/// A clip that plays along with the one of a [`ClipPlayer`], such as "wave" while walking.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct ClipLayer {
    /// Name of the [`Clip`](crate::Clip).
    pub clip: String,
    /// From 0 to 1.
    pub weight: f32,
    pub speed: f32,
    pub repeats: bool,
    /// Adds its movement to the others, instead of taking their place.
    pub is_added: bool,
    /// Moves only this bone and those below. Empty for all of them.
    pub below: String,
    /// See [`ClipPlayer::seconds`].
    #[reflect(ignore)]
    pub seconds: f32,
}

/// The clips that a player leaves little by little.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fading {
    /// The clip of the last frame, and since when it plays.
    current: Option<(String, f32)>,
    /// From the oldest one.
    past: Vec<PastClip>,
}

#[derive(Clone, Debug, PartialEq)]
struct PastClip {
    clip: String,
    seconds: f32,
    speed: f32,
    repeats: bool,
    /// How much it took the place of those before, when it was left.
    weight: f32,
}

/// Past this many, the oldest ones do not show anymore.
const MOST_PAST: usize = 4;

impl Default for ClipPlayer {
    fn default() -> Self {
        Self {
            clip: String::new(),
            is_playing: true,
            repeats: true,
            speed: 1.0,
            fade: 0.2,
            layers: Vec::new(),
            seconds: 0.0,
            fading: Fading::default(),
        }
    }
}

impl Default for ClipLayer {
    fn default() -> Self {
        Self {
            clip: String::new(),
            weight: 1.0,
            speed: 1.0,
            repeats: true,
            is_added: false,
            below: String::new(),
            seconds: 0.0,
        }
    }
}

impl ClipPlayer {
    /// What to show at a moment, without any fade.
    ///
    /// # Arguments
    ///
    /// * `seconds` - since the player started
    /// * `length` - gives the one of a clip in seconds, or `None` if there is no such clip
    pub fn samples_at(
        &self,
        seconds: f32,
        length: impl Fn(&str) -> Option<f32>,
    ) -> Vec<ClipSample> {
        let clip = length(&self.clip).map(|length| {
            let moment = moment(seconds * self.speed, self.speed, self.repeats, length);
            sample(&self.clip, moment, 1.0)
        });
        let layers = self.layers.iter();
        let layers = layers.filter_map(|it| it.sample(seconds * it.speed, &length));
        clip.into_iter().chain(layers).collect()
    }

    /// What to show now in a game, then lets time go by.
    ///
    /// # Arguments
    ///
    /// * `delta` - how long until the next frame, in seconds
    /// * `length` - gives the one of a clip in seconds, or `None` if there is no such clip
    pub fn advance(&mut self, delta: f32, length: impl Fn(&str) -> Option<f32>) -> Vec<ClipSample> {
        self.follow_clip(&length);
        let mut samples = Vec::new();
        for past in &mut self.fading.past {
            if let Some(length) = length(&past.clip) {
                let moment = moment(past.seconds, past.speed, past.repeats, length);
                samples.push(sample(&past.clip, moment, past.weight));
                past.seconds = later(past.seconds, delta * past.speed, past.repeats, length);
            }
        }
        if let (Some(length), Some((clip, age))) = (length(&self.clip), &mut self.fading.current) {
            let moment = moment(self.seconds, self.speed, self.repeats, length);
            let weight = weight(*age, self.fade);
            let is_first = self.fading.past.is_empty();
            samples.push(sample(clip, moment, if is_first { 1.0 } else { weight }));
            self.seconds = later(self.seconds, delta * self.speed, self.repeats, length);
            *age += delta;
            if weight >= 1.0 {
                self.fading.past.clear();
            }
        }
        for layer in &mut self.layers {
            samples.extend(layer.sample(layer.seconds, &length));
            if let Some(length) = length(&layer.clip) {
                let step = delta * layer.speed;
                layer.seconds = later(layer.seconds, step, layer.repeats, length);
            }
        }
        samples
    }

    /// Starts to leave the last clip if there is another one. The oldest clip that remains has
    /// nothing below it, so it counts whole.
    ///
    /// # Arguments
    ///
    /// * `length` - gives the one of a clip in seconds, or `None` if there is no such clip
    fn follow_clip(&mut self, length: &impl Fn(&str) -> Option<f32>) {
        let is_same = |(clip, _): &(String, f32)| *clip == self.clip;
        if length(&self.clip).is_none() || self.fading.current.as_ref().is_some_and(is_same) {
            return;
        }
        let last = self.fading.current.replace((self.clip.clone(), 0.0));
        let Some((clip, age)) = last else {
            return;
        };
        let weight = weight(age, self.fade);
        let past = &mut self.fading.past;
        past.push(PastClip {
            clip,
            seconds: self.seconds,
            speed: self.speed,
            repeats: self.repeats,
            weight,
        });
        let extra = past.len().saturating_sub(MOST_PAST);
        past.drain(..extra);
        past[0].weight = 1.0;
        self.seconds = 0.0;
    }
}

impl ClipLayer {
    /// What to show, or `None` if there is no such clip.
    ///
    /// # Arguments
    ///
    /// * `seconds` - since the layer started, at its own speed
    /// * `length` - gives the one of a clip in seconds, or `None` if there is no such clip
    fn sample(&self, seconds: f32, length: impl Fn(&str) -> Option<f32>) -> Option<ClipSample> {
        let length = length(&self.clip)?;
        Some(ClipSample {
            clip: self.clip.clone(),
            moment: moment(seconds, self.speed, self.repeats, length),
            weight: self.weight,
            mix: if self.is_added { Mix::Add } else { Mix::Cover },
            below: self.below.clone(),
        })
    }
}

/// A clip that takes the place of those before it.
///
/// # Arguments
///
/// * `clip` - its name
/// * `moment` - in seconds
/// * `weight` - from 0 to 1
fn sample(clip: &str, moment: f32, weight: f32) -> ClipSample {
    ClipSample {
        clip: clip.to_owned(),
        moment,
        weight,
        mix: Mix::Replace,
        below: String::new(),
    }
}

/// How much a clip took the place of the last one. It starts and ends slowly.
///
/// # Arguments
///
/// * `age` - since when it plays, in seconds
/// * `fade` - how long it takes
fn weight(age: f32, fade: f32) -> f32 {
    match age < fade {
        true => {
            let ratio = (age / fade).max(0.0);
            ratio * ratio * (3.0 - 2.0 * ratio)
        }
        false => 1.0,
    }
}

/// The moment to show in a clip. Backwards, one that does not repeat starts from its end.
///
/// # Arguments
///
/// * `seconds` - since the start, at the speed of the clip
/// * `speed` - below 0 to go backwards
/// * `repeats` - whether it starts again at the end
/// * `length` - how long the clip lasts, in seconds
fn moment(seconds: f32, speed: f32, repeats: bool, length: f32) -> f32 {
    match repeats && length > 0.0 {
        true => seconds.rem_euclid(length),
        false if speed < 0.0 => (length + seconds).clamp(0.0, length.max(0.0)),
        false => seconds.clamp(0.0, length.max(0.0)),
    }
}

/// Lets time go by. The result stays small, since a large number would lose its precision.
///
/// # Arguments
///
/// * `seconds` - since the start, at the speed of the clip
/// * `step` - what to add
/// * `repeats` - whether the clip starts again at the end
/// * `length` - how long it lasts, in seconds
fn later(seconds: f32, step: f32, repeats: bool, length: f32) -> f32 {
    let next = seconds + step;
    match repeats && length > 0.0 {
        true => next % length,
        false => next.clamp(-length.max(0.0), length.max(0.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every clip lasts 2 seconds, but the one without a name does not exist.
    fn length(clip: &str) -> Option<f32> {
        (!clip.is_empty()).then_some(2.0)
    }

    fn walk() -> ClipPlayer {
        ClipPlayer {
            clip: "walk".to_owned(),
            fade: 1.0,
            ..ClipPlayer::default()
        }
    }

    /// The name, the moment and the weight of each clip.
    fn read(samples: &[ClipSample]) -> Vec<(&str, f32, f32)> {
        let read = samples.iter();
        read.map(|it| (&*it.clip, it.moment, it.weight)).collect()
    }

    #[test]
    fn a_clip_repeats_or_stops() {
        assert_eq!(moment(2.5, 1.0, true, 2.0), 0.5);
        assert_eq!(moment(-0.5, 1.0, true, 2.0), 1.5);
        assert_eq!(moment(2.5, 1.0, false, 2.0), 2.0);
        assert_eq!(moment(1.0, 1.0, false, 0.0), 0.0);
        let backwards = [0.0, -0.5, -9.0].map(|it| moment(it, -1.0, false, 2.0));
        assert_eq!(backwards, [2.0, 1.5, 0.0]);
    }

    #[test]
    fn another_clip_comes_little_by_little() {
        let mut player = walk();
        assert_eq!(read(&player.advance(0.5, length)), [("walk", 0.0, 1.0)]);
        player.clip = "run".to_owned();
        let samples = player.advance(0.5, length);
        assert_eq!(read(&samples), [("walk", 0.5, 1.0), ("run", 0.0, 0.0)]);
        // Changed again before the end.
        player.clip = "jump".to_owned();
        let samples = player.advance(1.0, length);
        let expected = [("walk", 1.0, 1.0), ("run", 0.5, 0.5), ("jump", 0.0, 0.0)];
        assert_eq!(read(&samples), expected);
        // It is alone after one last frame with the others.
        assert_eq!(player.advance(0.5, length).len(), 3);
        assert_eq!(read(&player.advance(0.5, length)), [("jump", 1.5, 1.0)]);
    }

    #[test]
    fn a_clip_that_does_not_exist_changes_nothing() {
        let mut player = walk();
        player.advance(0.5, length);
        player.clip.clear();
        assert!(player.advance(0.5, length).is_empty());
        player.clip = "walk".to_owned();
        assert_eq!(read(&player.advance(0.5, length)), [("walk", 0.5, 1.0)]);
    }

    #[test]
    fn layers_have_their_own_time() {
        let mut player = walk();
        player.layers.push(ClipLayer {
            clip: "wave".to_owned(),
            weight: 0.4,
            speed: 2.0,
            ..ClipLayer::default()
        });
        player.advance(0.5, length);
        let expected = [("walk", 0.5, 1.0), ("wave", 1.0, 0.4)];
        assert_eq!(read(&player.advance(0.5, length)), expected);
        assert_eq!(read(&player.samples_at(0.5, length)), expected);
    }
}
