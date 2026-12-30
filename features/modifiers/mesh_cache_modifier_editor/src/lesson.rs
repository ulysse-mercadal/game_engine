//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};
use std::f32::consts::TAU;

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Plays an animation that is in a file", sample).in_loop();

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    const IMAGES: u8 = 12;
    let still = Sample::grid(12);
    let places: Vec<_> = (0..=IMAGES)
        .flat_map(|image| flag(still.clone(), f32::from(image) / f32::from(IMAGES)))
        .collect();
    let numbers = [
        1,
        still.mesh.positions().len() as i32,
        0,
        0,
        i32::from(IMAGES) + 1,
    ];
    let numbers = numbers.into_iter().flat_map(i32::to_le_bytes);
    let places = places.into_iter().flat_map(f32::to_le_bytes);
    let file = b"POINTCACHE2\0"
        .iter()
        .copied()
        .chain(numbers)
        .chain(places);
    let file = file.collect();
    still
        .set("file", Sample::FILE)
        .set("image", part * f32::from(IMAGES))
        .with_file(file)
}

/// The places of the vertices of a flag in the wind.
///
/// # Arguments
///
/// * `sample` - The flag, before the wind.
/// * `moment` - From 0 to 1, where everything starts again.
fn flag(sample: Sample, moment: f32) -> Vec<f32> {
    let waving = sample.moved(|[x, _, z]| {
        let away = x / 1.6 + 0.5;
        let wave = (away * 7.0 - moment * TAU).sin();
        [x * 0.9, -0.65 * z, 0.24 * away * wave]
    });
    let places = waving.mesh.positions().iter();
    places.flat_map(|place| place.to_array()).collect()
}
