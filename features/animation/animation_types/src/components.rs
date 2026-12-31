use crate::{Curve, Target};
use bevy_reflect::Reflect;
use engine_api::ecs::{Component, Resource, World};
use engine_api::{Command, CommandError};

/// Changes the other components of the entity as time goes by.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "animation.curves")]
pub struct Curves(pub Vec<Curve>);

impl Curves {
    /// The curve that drives a number, if there is one.
    ///
    /// # Arguments
    ///
    /// * `target` - The number.
    pub fn get(&self, target: &Target) -> Option<&Curve> {
        self.0.iter().find(|curve| curve.target == *target)
    }

    /// The curve that drives a number, if there is one, to change it.
    ///
    /// # Arguments
    ///
    /// * `target` - The number.
    pub fn get_mut(&mut self, target: &Target) -> Option<&mut Curve> {
        self.0.iter_mut().find(|curve| curve.target == *target)
    }

    /// The curve that drives a number. Adds an empty one if there is none.
    ///
    /// # Arguments
    ///
    /// * `target` - The number.
    pub fn get_or_add(&mut self, target: &Target) -> &mut Curve {
        let known = self.0.iter().position(|curve| curve.target == *target);
        let index = known.unwrap_or_else(|| {
            self.0.push(Curve::new(target.clone()));
            self.0.len() - 1
        });
        &mut self.0[index]
    }
}

/// Plays the [`Curves`] of the entity in the game. The editor shows them without it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "animation.playback")]
pub struct Playback {
    pub is_playing: bool,
    /// Starts again at the end, or stays on the last frame.
    pub repeats: bool,
    /// Goes backwards below 0.
    pub speed: f32,
    /// Since the first frame, at normal speed. It is not saved: a game starts from 0.
    #[reflect(ignore)]
    pub seconds: f32,
    /// Its first frame was shown. It is not saved either.
    #[reflect(ignore)]
    pub is_started: bool,
}

impl Playback {
    /// Whether its first frame is the last one of the timeline: it goes backwards, does not repeat,
    /// and was not shown yet.
    pub fn starts_from_the_end(&self) -> bool {
        !self.is_started && !self.repeats && self.speed < 0.0 && self.seconds == 0.0
    }
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            is_playing: true,
            repeats: true,
            speed: 1.0,
            seconds: 0.0,
            is_started: false,
        }
    }
}

/// The frames that the animations of the scene last. A scene without it has the default one.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq)]
#[component(id = "animation.timeline", always_active)]
pub struct Timeline {
    pub start: i32,
    /// The last frame that is shown.
    pub end: i32,
    pub frames_per_second: f32,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            start: 1,
            end: 250,
            frames_per_second: 24.0,
        }
    }
}

impl Timeline {
    /// In frames. The last one lasts as long as the others.
    pub fn length(&self) -> f32 {
        (i64::from(self.end) - i64::from(self.start) + 1).max(1) as f32
    }

    /// When the last frame starts, in seconds after the first one, at normal speed.
    pub fn last_moment(&self) -> f32 {
        (self.length() - 1.0) / self.frames_per_second
    }

    /// The frame that the curves of an entity are at. If they play backwards without
    /// repeating, they start from the end.
    ///
    /// # Arguments
    ///
    /// * `playback` - How the entity plays its curves.
    pub fn frame_at(&self, playback: &Playback) -> f32 {
        let frames = playback.seconds * self.frames_per_second;
        let last = self.length() - 1.0;
        let since_start = match playback.repeats {
            true => frames.rem_euclid(self.length()),
            false if playback.starts_from_the_end() => last,
            false if playback.seconds >= self.last_moment() => last,
            false => frames.clamp(0.0, last),
        };
        self.start as f32 + since_start
    }
}

/// The moment that the editor shows, in frames. `None` leaves everything as it is, and is what
/// a game starts with: its animations follow their own [`Playback`].
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
#[resource(id = "animation.playhead")]
pub struct Playhead(pub Option<f32>);

/// Moves the [`Playhead`].
pub struct ShowFrame(pub Option<f32>);

impl Command for ShowFrame {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let playhead = world.resource_mut::<Playhead>();
        let mut playhead = playhead.ok_or_else(|| CommandError::new("nothing plays animations"))?;
        let old = std::mem::replace(&mut *playhead, Playhead(self.0));
        Ok(Box::new(Self(old.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timeline_can_have_every_frame() {
        let timeline = Timeline {
            start: i32::MIN,
            end: i32::MAX,
            ..Timeline::default()
        };
        assert_eq!(timeline.length(), 2.0_f32.powi(32));
    }
}
