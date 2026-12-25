//! Tells the wheel of a mouse from fingers on a trackpad.

use egui::{Event, InputState, MouseWheelUnit, Vec2};

/// How much closer to get for each point that the wheel scrolls.
const WHEEL_SPEED: f32 = 0.005;

/// Reads what the user scrolls and pinches.
#[derive(Default)]
pub struct Scroll {
    /// The last thing that scrolled was a trackpad.
    is_trackpad: bool,
}

/// What the user did since the last frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scrolled {
    /// How far two fingers moved, in points.
    pub fingers: Vec2,
    /// How much closer to get: 0 does nothing, and this is added for each step.
    pub closer: f32,
}

impl Scroll {
    /// What the user scrolled in this frame.
    ///
    /// A wheel counts notches, and a trackpad counts points. With the command key, a
    /// trackpad zooms instead, for those that cannot pinch. The scroll of a wheel is
    /// spread over several frames, unlike its events.
    ///
    /// # Arguments
    ///
    /// * `input` - What the user does.
    pub fn read(&mut self, input: &InputState) -> Scrolled {
        let mut fingers = Vec2::ZERO;
        for event in &input.events {
            let Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            self.is_trackpad = *unit == MouseWheelUnit::Point;
            if self.is_trackpad && !modifiers.command {
                fingers += *delta;
            }
        }
        let wheel = match self.is_trackpad {
            true => 0.0,
            false => input.smooth_scroll_delta().y * WHEEL_SPEED,
        };
        Scrolled {
            fingers,
            closer: wheel + input.zoom_delta().ln(),
        }
    }
}
