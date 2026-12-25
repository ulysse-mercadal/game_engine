//! What an animation is made of: curves that give the value of a property at each frame.
//!
//! A curve can drive any number of any component. The ways to go from a key to the next one,
//! and what transforms a whole curve, are plugged in by other plugins, see [`Interpolations`]
//! and [`CurveModifiers`].

mod components;
mod curve;
mod evaluate;
mod handles;
mod interpolation;
mod modifier;
mod property;

pub use components::{Curves, Playback, Playhead, ShowFrame, Timeline};
pub use curve::{Curve, Extrapolation, Key, Target};
pub use evaluate::Evaluator;
pub use handles::{Handle, HandleKind};
pub use interpolation::{BEZIER, CONSTANT, Easing, Interpolation, Interpolations, LINEAR, Segment};
pub use modifier::{
    AppliedModifier, CurveModifier, CurveModifiers, ModifiedCurve, Parameter, ParameterKind,
};
pub use property::{Channels, ValueKind, nearest_angles, properties, read, simplest_angles, write};
