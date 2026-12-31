use crate::{ClipSample, Mix};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use engine_api::ecs::Component;

/// Moves the bones below the entity along with a clip, and with others over it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "skeleton.clip_player")]
pub struct ClipPlayer {
    /// Name of the [`Clip`](crate::Clip). A game changes it to play another one. While there is
    /// none with this name, the last one goes on. Empty to go back to rest.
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
    /// The moment of the clip. It is not saved: a game starts from 0, or from the end for a clip
    /// that goes backwards once.
    #[reflect(ignore)]
    pub seconds: f32,
    #[reflect(ignore)]
    pub fading: Fading,
}

/// A clip that plays along with the one of a [`ClipPlayer`], such as "wave" while walking.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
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
    /// The clip of the last frame. Another one starts from its beginning.
    #[reflect(ignore)]
    pub playing: String,
}

/// The clips that a player leaves little by little.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fading {
    /// The clip of the last frame.
    current: Option<PlayedClip>,
    /// Since when it plays, in seconds.
    age: f32,
    /// From the oldest one, with how much each one took the place of those before.
    past: Vec<(PlayedClip, f32)>,
}

/// A clip as it was in the last frame.
#[derive(Clone, Debug, PartialEq)]
struct PlayedClip {
    clip: String,
    seconds: f32,
    speed: f32,
    repeats: bool,
}

/// Past this many, the one that shows the least is left out.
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
            playing: String::new(),
        }
    }
}

impl ClipPlayer {
    /// What to show at a moment, without any fade.
    ///
    /// # Arguments
    ///
    /// * `seconds` - Since the player started.
    /// * `length` - Gives the one of a clip in seconds, or `None` if there is no such clip.
    pub fn samples_at(
        &self,
        seconds: f32,
        length: impl Fn(&str) -> Option<f32>,
    ) -> Vec<ClipSample> {
        let clip = length(&self.clip).map(|length| {
            let moment = moment_since(seconds, self.speed, self.repeats, length);
            sample(&self.clip, moment, 1.0)
        });
        let layers = self.layers.iter();
        let layers = layers.filter_map(|it| {
            let moment = moment_since(seconds, it.speed, it.repeats, length(&it.clip)?);
            Some(it.sample(moment))
        });
        clip.into_iter().chain(layers).collect()
    }

    /// What to show now in a game, then lets time go by.
    ///
    /// # Arguments
    ///
    /// * `delta` - How long until the next frame, in seconds.
    /// * `length` - Gives the one of a clip in seconds, or `None` if there is no such clip.
    pub fn advance(&mut self, delta: f32, length: impl Fn(&str) -> Option<f32>) -> Vec<ClipSample> {
        let main = |clip: &str| match clip {
            "" => Some(0.0),
            clip => length(clip),
        };
        self.follow_clip(&main);
        let mut samples = Vec::new();
        for (past, weight) in &mut self.fading.past {
            samples.extend(past.advance(delta, *weight, main));
        }
        if let Some(current) = &mut self.fading.current {
            let is_alone = self.fading.past.is_empty();
            let weight = weight(self.fading.age, self.fade);
            let shown = current.advance(delta, if is_alone { 1.0 } else { weight }, main);
            samples.extend(shown.filter(|it| !is_alone || !it.clip.is_empty()));
            self.seconds = current.seconds;
            self.fading.age += delta;
            if weight >= 1.0 {
                self.fading.past.clear();
            }
        }
        let layers = self.layers.iter_mut();
        samples.extend(layers.filter_map(|layer| layer.advance(delta, &length)));
        samples
    }

    /// Reads what the game asks for. It starts to leave the last clip if there is another one.
    ///
    /// # Arguments
    ///
    /// * `length` - Gives the one of a clip in seconds, or `None` if there is no such clip.
    fn follow_clip(&mut self, length: &impl Fn(&str) -> Option<f32>) {
        let Some(length) = length(&self.clip) else {
            return;
        };
        let mut wanted = PlayedClip {
            clip: self.clip.clone(),
            seconds: self.seconds,
            speed: self.speed,
            repeats: self.repeats,
        };
        let last = self.fading.current.take();
        if last.as_ref().is_some_and(|last| last.clip == wanted.clip) {
            self.fading.current = Some(wanted);
            return;
        }
        let is_moment_chosen = last.as_ref().is_some_and(|it| it.seconds != self.seconds);
        if !is_moment_chosen && (last.is_some() || self.seconds == 0.0) {
            wanted.seconds = first_moment(self.speed, self.repeats, length);
        }
        self.fading.current = Some(wanted);
        if let Some(last) = last {
            let weight = weight(self.fading.age, self.fade);
            self.fading.leave(last, weight);
        }
        self.fading.age = 0.0;
    }
}

impl Fading {
    /// Adds a clip to those that are left. The oldest one has nothing below it, so it counts
    /// whole.
    ///
    /// # Arguments
    ///
    /// * `clip` - The one to leave.
    /// * `weight` - How much it took the place of those before.
    fn leave(&mut self, clip: PlayedClip, weight: f32) {
        self.past.push((clip, weight));
        self.past[0].1 = 1.0;
        if self.past.len() > MOST_PAST {
            self.past.remove(self.least_seen());
            self.past[0].1 = 1.0;
        }
    }

    /// The position of the past clip that shows the least. Those after it hide it.
    fn least_seen(&self) -> usize {
        let mut visible = 1.0;
        let mut least = (0, f32::INFINITY);
        for (index, (_, weight)) in self.past.iter().enumerate().rev() {
            if visible * weight < least.1 {
                least = (index, visible * weight);
            }
            visible *= 1.0 - weight;
        }
        least.0
    }
}

impl PlayedClip {
    /// What to show, then lets time go by. `None` if there is no such clip.
    ///
    /// # Arguments
    ///
    /// * `delta` - How long until the next frame, in seconds.
    /// * `weight` - From 0 to 1.
    /// * `length` - Gives the one of a clip in seconds, or `None` if there is no such clip.
    fn advance(
        &mut self,
        delta: f32,
        weight: f32,
        length: impl Fn(&str) -> Option<f32>,
    ) -> Option<ClipSample> {
        let length = length(&self.clip)?;
        let now = moment(self.seconds, self.repeats, length);
        self.seconds = moment(now + delta * self.speed, self.repeats, length);
        Some(sample(&self.clip, now, weight))
    }
}

impl ClipLayer {
    /// What to show, then lets time go by. `None` if there is no such clip.
    ///
    /// # Arguments
    ///
    /// * `delta` - How long until the next frame, in seconds.
    /// * `length` - Gives the one of a clip in seconds, or `None` if there is no such clip.
    fn advance(&mut self, delta: f32, length: impl Fn(&str) -> Option<f32>) -> Option<ClipSample> {
        if self.clip.is_empty() && !self.playing.is_empty() {
            self.playing.clear();
            self.seconds = 0.0;
        }
        let length = length(&self.clip)?;
        if self.playing != self.clip {
            if !self.playing.is_empty() || self.seconds == 0.0 {
                self.seconds = first_moment(self.speed, self.repeats, length);
            }
            self.playing.clone_from(&self.clip);
        }
        let now = moment(self.seconds, self.repeats, length);
        self.seconds = moment(now + delta * self.speed, self.repeats, length);
        Some(self.sample(now))
    }

    /// What to show.
    ///
    /// # Arguments
    ///
    /// * `moment` - The one of the clip, in seconds.
    fn sample(&self, moment: f32) -> ClipSample {
        ClipSample {
            clip: self.clip.clone(),
            moment,
            weight: self.weight,
            mix: if self.is_added { Mix::Add } else { Mix::Cover },
            below: self.below.clone(),
        }
    }
}

/// A clip that takes the place of those before it.
///
/// # Arguments
///
/// * `clip` - Its name.
/// * `moment` - In seconds.
/// * `weight` - From 0 to 1.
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
/// * `age` - Since when it plays, in seconds.
/// * `fade` - How long it takes.
fn weight(age: f32, fade: f32) -> f32 {
    match age < fade {
        true => {
            let ratio = (age / fade).max(0.0);
            ratio * ratio * (3.0 - 2.0 * ratio)
        }
        false => 1.0,
    }
}

/// The moment of a clip that is the same as this one, but inside of it.
///
/// # Arguments
///
/// * `seconds` - The moment.
/// * `repeats` - Whether the clip starts again at the end.
/// * `length` - How long it lasts, in seconds.
fn moment(seconds: f32, repeats: bool, length: f32) -> f32 {
    match repeats && length > 0.0 {
        true => seconds.rem_euclid(length),
        false => seconds.clamp(0.0, length.max(0.0)),
    }
}

/// Where a clip starts: at its end if it goes backwards once.
///
/// # Arguments
///
/// * `speed` - Below 0 to go backwards.
/// * `repeats` - Whether it starts again at the end.
/// * `length` - How long it lasts, in seconds.
fn first_moment(speed: f32, repeats: bool, length: f32) -> f32 {
    match speed < 0.0 && !repeats {
        true => length,
        false => 0.0,
    }
}

/// The moment of a clip some time after its start.
///
/// # Arguments
///
/// * `seconds` - Since the start.
/// * `speed` - Below 0 to go backwards.
/// * `repeats` - Whether it starts again at the end.
/// * `length` - How long it lasts, in seconds.
fn moment_since(seconds: f32, speed: f32, repeats: bool, length: f32) -> f32 {
    let start = first_moment(speed, repeats, length);
    moment(start + seconds * speed, repeats, length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every clip lasts 2 seconds, but "?" does not exist.
    ///
    /// # Arguments
    ///
    /// * `clip` - The name of the clip.
    fn length(clip: &str) -> Option<f32> {
        (clip != "?" && !clip.is_empty()).then_some(2.0)
    }

    fn walk() -> ClipPlayer {
        ClipPlayer {
            clip: "walk".to_owned(),
            fade: 1.0,
            ..ClipPlayer::default()
        }
    }

    /// The name, the moment and the weight of each clip.
    ///
    /// # Arguments
    ///
    /// * `samples` - The clips.
    fn read(samples: &[ClipSample]) -> Vec<(&str, f32, f32)> {
        let read = samples.iter();
        read.map(|it| (&*it.clip, it.moment, it.weight)).collect()
    }

    #[test]
    fn a_clip_repeats_or_stops() {
        assert_eq!(moment(2.5, true, 2.0), 0.5);
        assert_eq!(moment(-0.5, true, 2.0), 1.5);
        assert_eq!(moment(2.5, false, 2.0), 2.0);
        assert_eq!(moment(1.0, false, 0.0), 0.0);
        let backwards = [0.0, 0.5, 9.0].map(|it| moment_since(it, -1.0, false, 2.0));
        assert_eq!(backwards, [2.0, 1.5, 0.0]);
    }

    /// The clip changes again before the end. The new one is alone after one last frame
    /// with the others.
    #[test]
    fn another_clip_comes_little_by_little() {
        let mut player = walk();
        assert_eq!(read(&player.advance(0.5, length)), [("walk", 0.0, 1.0)]);
        player.clip = "run".to_owned();
        let samples = player.advance(0.5, length);
        assert_eq!(read(&samples), [("walk", 0.5, 1.0), ("run", 0.0, 0.0)]);
        player.clip = "jump".to_owned();
        let samples = player.advance(1.0, length);
        let expected = [("walk", 1.0, 1.0), ("run", 0.5, 0.5), ("jump", 0.0, 0.0)];
        assert_eq!(read(&samples), expected);
        assert_eq!(player.advance(0.5, length).len(), 3);
        assert_eq!(read(&player.advance(0.5, length)), [("jump", 1.5, 1.0)]);
    }

    #[test]
    fn the_last_clip_goes_on_until_the_next_one_is_known() {
        let mut player = walk();
        player.advance(0.5, length);
        player.clip = "?".to_owned();
        assert_eq!(read(&player.advance(0.5, length)), [("walk", 0.5, 1.0)]);
        player.clip = "run".to_owned();
        let samples = player.advance(0.5, length);
        assert_eq!(read(&samples), [("walk", 1.0, 1.0), ("run", 0.0, 0.0)]);
    }

    #[test]
    fn without_a_clip_it_goes_back_to_rest() {
        let mut player = walk();
        player.advance(0.5, length);
        player.clip.clear();
        player.advance(0.5, length);
        let samples = player.advance(0.5, length);
        assert_eq!(read(&samples), [("walk", 1.0, 1.0), ("", 0.0, 0.5)]);
        player.advance(0.5, length);
        assert!(player.advance(0.5, length).is_empty());
    }

    /// A door that closes turns back from where it is.
    #[test]
    fn a_clip_that_is_left_keeps_its_speed() {
        let mut player = walk();
        player.advance(0.5, length);
        player.clip = "door".to_owned();
        player.speed = -1.0;
        player.repeats = false;
        let samples = player.advance(0.5, length);
        assert_eq!(read(&samples), [("walk", 0.5, 1.0), ("door", 2.0, 0.0)]);
        let samples = player.advance(0.5, length);
        assert_eq!(read(&samples), [("walk", 1.0, 1.0), ("door", 1.5, 0.5)]);
        player.speed = 1.0;
        player.advance(0.25, length);
        assert_eq!(player.seconds, 1.25);
    }

    #[test]
    fn a_game_can_choose_the_first_moment() {
        let mut player = walk();
        player.advance(0.5, length);
        player.clip = "run".to_owned();
        player.seconds = 1.0;
        let samples = player.advance(0.5, length);
        assert_eq!(read(&samples), [("walk", 0.5, 1.0), ("run", 1.0, 0.0)]);
    }

    #[test]
    fn many_changes_leave_out_what_shows_the_least() {
        let mut player = walk();
        player.advance(1.0, length);
        for clip in ["a", "b", "c", "d", "e", "f"] {
            player.clip = clip.to_owned();
            let samples = player.advance(0.05, length);
            assert_eq!((&*samples[0].clip, samples[0].weight), ("walk", 1.0));
            assert!(samples.len() <= MOST_PAST + 1);
            assert!(samples[1..].iter().all(|it| it.weight < 0.1));
        }
    }

    #[test]
    fn another_clip_of_a_layer_starts_from_its_beginning() {
        let mut player = walk();
        player.layers.push(ClipLayer {
            clip: "wave".to_owned(),
            repeats: false,
            ..ClipLayer::default()
        });
        player.advance(5.0, length);
        assert_eq!(player.advance(0.5, length)[1].moment, 2.0);
        player.layers[0].clip = "punch".to_owned();
        assert_eq!(player.advance(0.5, length)[1].moment, 0.0);
        assert_eq!(player.advance(0.5, length)[1].moment, 0.5);
    }

    /// A punch that the game takes away can be thrown again.
    #[test]
    fn the_same_clip_of_a_layer_starts_again_after_none() {
        let mut player = walk();
        player.layers.push(ClipLayer {
            clip: "punch".to_owned(),
            repeats: false,
            ..ClipLayer::default()
        });
        player.advance(5.0, length);
        assert_eq!(player.advance(0.5, length)[1].moment, 2.0);
        player.layers[0].clip.clear();
        assert_eq!(player.advance(0.5, length).len(), 1);
        player.layers[0].clip = "punch".to_owned();
        assert_eq!(player.advance(0.5, length)[1].moment, 0.0);
        assert_eq!(player.advance(0.5, length)[1].moment, 0.5);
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
