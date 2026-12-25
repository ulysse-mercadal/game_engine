//! The interpolations that every animation needs.

use animation_types::{BEZIER, CONSTANT, Interpolation, LINEAR, Segment};
use glam::Vec2;

const GROUP: &str = "Interpolation";

/// Keeps the value until the next key.
pub struct Constant;

impl Interpolation for Constant {
    fn id(&self) -> &'static str {
        CONSTANT
    }

    fn label(&self) -> &'static str {
        "Constant"
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn value(&self, segment: &Segment, frame: f32) -> f32 {
        match frame < segment.end.x {
            true => segment.start.y,
            false => segment.end.y,
        }
    }
}

/// Goes straight to the next key.
pub struct Linear;

impl Interpolation for Linear {
    fn id(&self) -> &'static str {
        LINEAR
    }

    fn label(&self) -> &'static str {
        "Linear"
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn order(&self) -> i32 {
        1
    }

    fn value(&self, segment: &Segment, frame: f32) -> f32 {
        segment.at(segment.progress(frame))
    }
}

/// Follows the handles of both keys.
pub struct Bezier;

impl Interpolation for Bezier {
    fn id(&self) -> &'static str {
        BEZIER
    }

    fn label(&self) -> &'static str {
        "Bezier"
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn order(&self) -> i32 {
        2
    }

    fn has_handles(&self) -> bool {
        true
    }

    fn value(&self, segment: &Segment, frame: f32) -> f32 {
        let points = control_points(segment);
        let frames = points.map(|point| point.x);
        bezier(points, moment_of(frames, frame)).y
    }
}

/// The four points of the curve between two keys. Handles that overlap are made
/// shorter, or there would be several values at a frame.
///
/// # Arguments
///
/// * `segment` - What is between the two keys.
fn control_points(segment: &Segment) -> [Vec2; 4] {
    let start = segment.start_handle - segment.start;
    let end = segment.end_handle - segment.end;
    let length = segment.end.x - segment.start.x;
    let covered = start.x.abs() + end.x.abs();
    let factor = if covered > length {
        length / covered
    } else {
        1.0
    };
    [
        segment.start,
        segment.start + start * factor,
        segment.end + end * factor,
        segment.end,
    ]
}

/// A point of a curve.
///
/// # Arguments
///
/// * `points` - Its start, both handles and its end.
/// * `at` - Where to look, from 0 to 1.
fn bezier(points: [Vec2; 4], at: f32) -> Vec2 {
    let [a, b, c, d] = points;
    let [ab, bc, cd] = [a.lerp(b, at), b.lerp(c, at), c.lerp(d, at)];
    ab.lerp(bc, at).lerp(bc.lerp(cd, at), at)
}

/// Halving this many times is as precise as an `f32`.
const HALVINGS: usize = 24;

/// Where the curve is at a frame, from 0 to 1. The frames only go up along it.
///
/// # Arguments
///
/// * `frames` - The frames of the start, both handles and the end.
/// * `frame` - The frame to find.
fn moment_of(frames: [f32; 4], frame: f32) -> f32 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..HALVINGS {
        let middle = (low + high) / 2.0;
        let found = bezier(frames.map(|frame| Vec2::new(frame, 0.0)), middle).x;
        match found < frame {
            true => low = middle,
            false => high = middle,
        }
    }
    (low + high) / 2.0
}
