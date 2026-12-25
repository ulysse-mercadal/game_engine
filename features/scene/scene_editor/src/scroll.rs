//! Tells the wheel of a mouse from fingers on a trackpad.

use editor_api::egui::{Event, InputState, MouseWheelUnit, Vec2};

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
    /// How much closer to get, see [`Orbit::zoom`](crate::orbit::Orbit::zoom).
    pub closer: f32,
}

impl Scroll {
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
            // A wheel counts notches, and not points.
            self.is_trackpad = *unit == MouseWheelUnit::Point;
            // With this key it is a zoom, for the trackpads that cannot pinch.
            if self.is_trackpad && !modifiers.command {
                fingers += *delta;
            }
        }
        let wheel = match self.is_trackpad {
            true => 0.0,
            // Spread over several frames, unlike the events.
            false => input.smooth_scroll_delta().y * WHEEL_SPEED,
        };
        Scrolled {
            fingers,
            closer: wheel + input.zoom_delta().ln(),
        }
    }
}
