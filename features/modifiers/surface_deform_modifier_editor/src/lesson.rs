//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};
use std::f32::consts::TAU;

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Stays on a surface that moves", sample).in_loop();

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let wave = |[x, _, z]: [f32; 3]| {
        let height = 0.15 * (x * 3.0 + part * TAU).sin() + 0.05 * (z * 3.0 + part * TAU).sin();
        [x, height - 0.2, z]
    };
    let ground = Sample::grid(12).moved(|[x, _, z]| [x, -0.2, z]);
    Sample::cube(2)
        .moved(|place| place.map(|along| along * 0.44))
        .set("rest", ground.places())
        .set_object("object", Sample::OTHER)
        .with_mesh(Sample::OTHER, [0.0; 3], ground.moved(wave))
}
