//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Makes light flatter on the large faces", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let sample = Sample::cube(3).smooth().moved(|place| {
        let far = |along: f32| if along.abs() > 0.4 { 1.0 } else { along * 2.4 };
        let is_corner = place.iter().filter(|along| along.abs() > 0.4).count();
        let inside = [1.0, 1.0, 0.9, 0.86][is_corner];
        place.map(|along| match along.abs() > 0.4 {
            true => along * 1.1 * inside,
            false => far(along) * 0.55,
        })
    });
    match part < 0.5 {
        true => sample,
        false => sample.set("by", "Area"),
    }
}
