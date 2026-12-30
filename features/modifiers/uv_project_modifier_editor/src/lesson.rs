//! The example of the modifier.

use glam::Affine3A;
use modeling_editor_types::{ModifierLesson, Paint, Sample};
use std::f32::consts::FRAC_PI_2;

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Projects an image from an object", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let at = [0.6 - 1.2 * part, 0.8, 0.6];
    let corners = [[-0.8, -0.8], [0.8, -0.8], [0.8, 0.8], [-0.8, 0.8]];
    let mut sample = Sample::grid(4)
        .mapped(|_| [0.0; 2])
        .set("projectors", vec![format!("{:?}", Sample::OTHER)])
        .set("map", "UV")
        .painted(Paint::Squares);
    for [x, z] in corners {
        sample = sample.line(&[at, [x, 0.0, z]]);
    }
    let place = Affine3A::from_translation(at.into()) * Affine3A::from_rotation_x(-FRAC_PI_2);
    sample.with_placed(Sample::OTHER, place, None)
}
