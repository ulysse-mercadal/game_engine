use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::Vec2;

/// Ids of those that the plugin `animation` brings. New keys are [`BEZIER`].
pub const CONSTANT: &str = "constant";
pub const LINEAR: &str = "linear";
pub const BEZIER: &str = "bezier";

/// A way to go from a key to the next one.
pub trait Interpolation: Send + Sync {
    /// Stable name, saved in the keys.
    fn id(&self) -> &'static str;

    /// What the user reads, in English.
    fn label(&self) -> &'static str;

    /// Title of those that go together in a menu, in English.
    fn group(&self) -> &'static str;

    /// Among all of them, in a menu.
    fn order(&self) -> i32 {
        0
    }

    /// Whether the handles of the keys change something.
    fn has_handles(&self) -> bool {
        false
    }

    /// Whether [`Segment::easing`] changes something.
    fn has_easing(&self) -> bool {
        false
    }

    /// The value at a frame of the segment.
    ///
    /// # Arguments
    ///
    /// * `segment` - What is between the two keys.
    /// * `frame` - The frame.
    fn value(&self, segment: &Segment, frame: f32) -> f32;
}

engine_api::extension_point! {
    /// The interpolations that keys can choose.
    pub Interpolations("animation.interpolations"): dyn Interpolation
}

/// A curve between two keys. Points are a frame, then a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub start: Vec2,
    pub start_handle: Vec2,
    pub end_handle: Vec2,
    pub end: Vec2,
    pub easing: Easing,
}

/// Which end of a segment is the slow one, or the lively one.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Easing {
    /// What suits the interpolation.
    #[default]
    Auto,
    In,
    Out,
    InOut,
}

impl Segment {
    /// How far a frame is, from 0 at the first key to 1 at the second one.
    ///
    /// # Arguments
    ///
    /// * `frame` - The frame.
    pub fn progress(&self, frame: f32) -> f32 {
        let length = self.end.x - self.start.x;
        match length > 0.0 {
            true => ((frame - self.start.x) / length).clamp(0.0, 1.0),
            false => 1.0,
        }
    }

    /// The value on the way from the first key to the second one.
    ///
    /// # Arguments
    ///
    /// * `progress` - How far to go, 0 at the first key and 1 at the second one. It can go past them.
    pub fn at(&self, progress: f32) -> f32 {
        self.start.y + (self.end.y - self.start.y) * progress
    }
}
